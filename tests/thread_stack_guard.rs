#![no_std]
#![no_main]
#![feature(abi_x86_interrupt)]

use bootloader_api::{BootInfo, entry_point};
use kernel_lib::{gdt::DOUBLE_FAULT_IST_INDEX, sync::Lazy};
use rust_system::{QemuExitCode, exit_qemu, hlt_loop, interrupts::PICS, serial_print, serial_println, thread};
use x86_64::{
    registers::control::Cr2,
    structures::{
        idt::{InterruptDescriptorTable, InterruptStackFrame},
        paging::Page,
    },
};

entry_point!(main, config = &rust_system::BOOTLOADER_CONFIG);

const TIMER_VECTOR: u8 = 32;

static TEST_IDT: Lazy<InterruptDescriptorTable> = Lazy::new(|| {
    let mut idt = InterruptDescriptorTable::new();
    unsafe {
        idt.double_fault
            .set_handler_fn(double_fault_handler)
            .set_stack_index(DOUBLE_FAULT_IST_INDEX);
    }
    idt[TIMER_VECTOR].set_handler_fn(timer_handler);
    idt
});

fn main(boot_info: &'static mut BootInfo) -> ! {
    serial_print!("thread_stack_guard::overflow_hits_guard_page...\t");
    rust_system::Kernel::init(boot_info);
    x86_64::instructions::interrupts::disable();
    TEST_IDT.load();

    thread::spawn(|| overflow(0)).unwrap().join();

    serial_println!("[failed]\n\nError: the thread stack overflow was not caught\n");
    exit_qemu(QemuExitCode::Failed);
    hlt_loop();
}

#[allow(unconditional_recursion)]
fn overflow(depth: u64) {
    overflow(core::hint::black_box(depth + 1));
}

extern "x86-interrupt" fn double_fault_handler(_stack_frame: InterruptStackFrame, _error_code: u64) -> ! {
    let fault = Cr2::read().ok().map(Page::containing_address);
    if fault.is_some() && fault == thread::current_stack_guard() {
        serial_println!("[ok]");
        exit_qemu(QemuExitCode::Success);
    } else {
        serial_println!("[failed]\n\nError: unexpected fault at {:?}\n", Cr2::read());
        exit_qemu(QemuExitCode::Failed);
    }
    hlt_loop();
}

extern "x86-interrupt" fn timer_handler(_stack_frame: InterruptStackFrame) {
    unsafe { PICS.lock().notify_end_of_interrupt(TIMER_VECTOR) };
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    rust_system::test_panic_handler(info)
}
