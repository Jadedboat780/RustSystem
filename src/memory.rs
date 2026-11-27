use kernel_lib::{paging::BootInfoFrameAllocator, sync::IrqSpinLock};
use x86_64::structures::paging::OffsetPageTable;

pub struct Memory {
    pub mapper: OffsetPageTable<'static>,
    pub frames: BootInfoFrameAllocator,
}

static MEMORY: IrqSpinLock<Option<Memory>> = IrqSpinLock::new(None);

pub fn init(memory: Memory) {
    *MEMORY.lock() = Some(memory);
}

pub fn with<R>(f: impl FnOnce(&mut Memory) -> R) -> R {
    f(MEMORY.lock().as_mut().expect("memory is not initialized"))
}
