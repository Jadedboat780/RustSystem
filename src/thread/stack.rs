use crate::memory;
use alloc::vec::Vec;
use kernel_lib::sync::IrqSpinLock;
use x86_64::{
    VirtAddr,
    structures::paging::{FrameAllocator, FrameDeallocator, Mapper, Page, PageTableFlags, Size4KiB, mapper::MapToError},
};

const REGION_START: u64 = 0x_5555_0000_0000;
const PAGE_SIZE: u64 = 4096;
pub const STACK_PAGES: u64 = 16;
pub const STACK_SIZE: u64 = STACK_PAGES * PAGE_SIZE;
const SLOT_SIZE: u64 = STACK_SIZE + PAGE_SIZE;

struct Slots {
    created: u64,
    free: Vec<u64>,
    in_use: usize,
}

static SLOTS: IrqSpinLock<Slots> = IrqSpinLock::new(Slots {
    created: 0,
    free: Vec::new(),
    in_use: 0,
});

pub struct Stack {
    slot: u64,
}

impl Stack {
    pub fn new() -> Result<Self, MapToError<Size4KiB>> {
        let slot = {
            let mut slots = SLOTS.lock();
            slots.in_use += 1;
            slots.free.pop().unwrap_or_else(|| {
                slots.created += 1;
                slots.created - 1
            })
        };
        let stack = Stack { slot };
        let mapped = memory::with(|memory| {
            for page in stack.pages() {
                let frame = memory.frames.allocate_frame().ok_or(MapToError::FrameAllocationFailed)?;
                let flags = PageTableFlags::PRESENT | PageTableFlags::WRITABLE;
                unsafe { memory.mapper.map_to(page, frame, flags, &mut memory.frames)?.flush() };
            }
            Ok(())
        });
        mapped.map(|()| stack)
    }

    fn base(&self) -> VirtAddr {
        VirtAddr::new(REGION_START + self.slot * SLOT_SIZE)
    }

    pub fn guard_page(&self) -> Page {
        Page::containing_address(self.base())
    }

    pub fn top(&self) -> VirtAddr {
        self.base() + SLOT_SIZE
    }

    fn pages(&self) -> impl Iterator<Item = Page> {
        let first = self.guard_page() + 1;
        Page::range(first, first + STACK_PAGES)
    }
}

impl Drop for Stack {
    fn drop(&mut self) {
        memory::with(|memory| {
            for page in self.pages() {
                if let Ok((frame, flush)) = memory.mapper.unmap(page) {
                    flush.flush();
                    unsafe { memory.frames.deallocate_frame(frame) };
                }
            }
        });
        let mut slots = SLOTS.lock();
        slots.free.push(self.slot);
        slots.in_use -= 1;
    }
}

pub fn stacks_in_use() -> usize {
    SLOTS.lock().in_use
}

pub fn stacks_created() -> u64 {
    SLOTS.lock().created
}
