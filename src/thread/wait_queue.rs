use super::ThreadId;
use alloc::collections::VecDeque;
use kernel_lib::sync::IrqSpinLock;
use x86_64::instructions::interrupts;

#[derive(Default)]
pub struct WaitQueue {
    waiters: IrqSpinLock<VecDeque<ThreadId>>,
}

impl WaitQueue {
    pub const fn new() -> Self {
        Self {
            waiters: IrqSpinLock::new(VecDeque::new()),
        }
    }

    pub fn wait_for<T>(&self, mut f: impl FnMut() -> Option<T>) -> T {
    super::assert_can_block();
        let were_enabled = interrupts::are_enabled();
        interrupts::disable();
        let value = loop {
            if let Some(value) = f() {
                break value;
            }
            self.waiters.lock().push_back(super::current_id());
            super::block();
        };
        if were_enabled {
            interrupts::enable();
        }
        value
    }

    pub fn wait_until(&self, mut condition: impl FnMut() -> bool) {
        self.wait_for(|| condition().then_some(()));
    }

    pub fn wake_one(&self) -> bool {
        while let Some(id) = self.pop() {
            if super::wake(id) {
                return true;
            }
        }
        false
    }

    pub fn wake_all(&self) -> usize {
        let mut woken = 0;
        while let Some(id) = self.pop() {
            woken += super::wake(id) as usize;
        }
        woken
    }

    pub fn len(&self) -> usize {
        self.waiters.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.waiters.lock().is_empty()
    }

    fn pop(&self) -> Option<ThreadId> {
        self.waiters.lock().pop_front()
    }
}
