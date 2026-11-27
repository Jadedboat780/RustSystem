#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(rust_system::test_runner)]
#![reexport_test_harness_main = "test_main"]

use bootloader_api::{BootInfo, entry_point};
use kernel_lib::ring_buffer::RingBuffer;

entry_point!(main);

fn main(_boot_info: &'static mut BootInfo) -> ! {
    test_main();
    rust_system::hlt_loop()
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    rust_system::test_panic_handler(info)
}

#[test_case]
fn test_fifo_order() {
    let mut buffer = RingBuffer::<u8, 4>::new();
    assert!(buffer.is_empty());
    buffer.push(1).unwrap();
    buffer.push(2).unwrap();
    assert_eq!(buffer.len(), 2);
    assert_eq!(buffer.pop(), Some(1));
    assert_eq!(buffer.pop(), Some(2));
    assert_eq!(buffer.pop(), None);
}

#[test_case]
fn test_full_rejects_push() {
    let mut buffer = RingBuffer::<u8, 2>::new();
    buffer.push(1).unwrap();
    buffer.push(2).unwrap();
    assert!(buffer.is_full());
    assert_eq!(buffer.push(3), Err(3));
    assert_eq!(buffer.pop(), Some(1));
}

#[test_case]
fn test_wraps_around() {
    let mut buffer = RingBuffer::<u32, 3>::new();
    for round in 0..10 {
        buffer.push(round).unwrap();
        buffer.push(round + 100).unwrap();
        assert_eq!(buffer.pop(), Some(round));
        assert_eq!(buffer.pop(), Some(round + 100));
    }
    assert!(buffer.is_empty());
}

#[test_case]
fn test_clear() {
    let mut buffer = RingBuffer::<u8, 2>::new();
    buffer.push(1).unwrap();
    buffer.clear();
    assert!(buffer.is_empty());
    assert_eq!(buffer.pop(), None);
}
