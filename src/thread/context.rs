use core::arch::global_asm;
use x86_64::VirtAddr;

global_asm!(
    r#"
.globl switch_context
.text
switch_context:
    push %rbp
    push %rbx
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, (%rdi)
    mov %rsi, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbx
    pop %rbp
    ret
"#,
    options(att_syntax)
);

unsafe extern "C" {
    pub fn switch_context(old_rsp: *mut u64, new_rsp: u64);
}

const SAVED_REGISTERS: u64 = 6;

pub unsafe fn init_stack(top: VirtAddr, entry: extern "C" fn() -> !) -> u64 {
    let top = top.align_down(16u64).as_u64();
    let frame = (top - 16 - SAVED_REGISTERS * 8) as *mut u64;
    unsafe {
        for i in 0..SAVED_REGISTERS as usize {
            frame.add(i).write(0);
        }
        frame.add(SAVED_REGISTERS as usize).write(entry as usize as u64);
        frame.add(SAVED_REGISTERS as usize + 1).write(0);
    }
    frame as u64
}
