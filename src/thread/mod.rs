mod context;
mod stack;

use alloc::{boxed::Box, collections::VecDeque, sync::Arc};
use core::{
    fmt,
    sync::atomic::{
        AtomicBool, AtomicU64,
        Ordering::{Acquire, Relaxed, Release},
    },
};
use kernel_lib::sync::IrqSpinLock;
use stack::Stack;
pub use stack::{STACK_SIZE, stacks_created, stacks_in_use};
use x86_64::{
    instructions::{hlt, interrupts},
    structures::paging::{Page, Size4KiB, mapper::MapToError},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ThreadId(u64);

impl fmt::Display for ThreadId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

struct Thread {
    id: ThreadId,
    rsp: u64,
    stack: Option<Stack>,
    entry: Option<Box<dyn FnOnce() + Send>>,
    finished: Arc<AtomicBool>,
}

struct Scheduler {
    current: Option<Box<Thread>>,
    ready: VecDeque<Box<Thread>>,
    dead: Option<Box<Thread>>,
}

static SCHEDULER: IrqSpinLock<Scheduler> = IrqSpinLock::new(Scheduler {
    current: None,
    ready: VecDeque::new(),
    dead: None,
});

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub fn init() {
    SCHEDULER.lock().current = Some(Box::new(Thread {
        id: ThreadId(0),
        rsp: 0,
        stack: None,
        entry: None,
        finished: Arc::new(AtomicBool::new(false)),
    }));
}

pub struct JoinHandle {
    id: ThreadId,
    finished: Arc<AtomicBool>,
}

impl JoinHandle {
    pub fn id(&self) -> ThreadId {
        self.id
    }

    pub fn is_finished(&self) -> bool {
        self.finished.load(Acquire)
    }

    pub fn join(self) {
        while !self.is_finished() {
            yield_now();
        }
    }
}

pub fn spawn<F: FnOnce() + Send + 'static>(f: F) -> Result<JoinHandle, MapToError<Size4KiB>> {
    let stack = Stack::new()?;
    let rsp = unsafe { context::init_stack(stack.top(), thread_entry) };
    let id = ThreadId(NEXT_ID.fetch_add(1, Relaxed));
    let finished = Arc::new(AtomicBool::new(false));
    let thread = Box::new(Thread {
        id,
        rsp,
        stack: Some(stack),
        entry: Some(Box::new(f)),
        finished: finished.clone(),
    });
    SCHEDULER.lock().ready.push_back(thread);
    Ok(JoinHandle { id, finished })
}

pub fn current_id() -> ThreadId {
    SCHEDULER.lock().current.as_ref().expect("scheduler is not initialized").id
}

pub fn current_stack_guard() -> Option<Page> {
    let scheduler = SCHEDULER.lock();
    scheduler.current.as_ref()?.stack.as_ref().map(Stack::guard_page)
}

pub fn ready_count() -> usize {
    SCHEDULER.lock().ready.len()
}

pub fn yield_now() -> bool {
    switch(false)
}

pub fn exit() -> ! {
    switch(true);
    unreachable!("an exited thread was scheduled again");
}

pub fn idle() {
    if !yield_now() {
        hlt();
    }
}

fn switch(exit: bool) -> bool {
    let were_enabled = interrupts::are_enabled();
    interrupts::disable();
    let switched = {
        let mut scheduler = SCHEDULER.lock();
        match scheduler.ready.pop_front() {
            Some(next) => {
                let new_rsp = next.rsp;
                let mut old = scheduler.current.replace(next).expect("scheduler is not initialized");
                let old_rsp = &raw mut old.rsp;
                if exit {
                    scheduler.dead = Some(old);
                } else {
                    scheduler.ready.push_back(old);
                }
                Some((old_rsp, new_rsp))
            }
            None if exit => panic!("the last runnable thread exited"),
            None => None,
        }
    };
    if let Some((old_rsp, new_rsp)) = switched {
        unsafe { context::switch_context(old_rsp, new_rsp) };
        reap();
    }
    if were_enabled {
        interrupts::enable();
    }
    switched.is_some()
}

fn reap() {
    let dead = SCHEDULER.lock().dead.take();
    drop(dead);
}

extern "C" fn thread_entry() -> ! {
    reap();
    let (entry, finished) = {
        let mut scheduler = SCHEDULER.lock();
        let current = scheduler.current.as_mut().expect("scheduler is not initialized");
        (current.entry.take().expect("thread started twice"), current.finished.clone())
    };
    interrupts::enable();
    entry();
    finished.store(true, Release);
    exit()
}
