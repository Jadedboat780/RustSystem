#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(rust_system::test_runner)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::{sync::Arc, vec, vec::Vec};
use bootloader_api::{BootInfo, entry_point};
use core::{
    hint::black_box,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};
use kernel_lib::sync::IrqSpinLock;
use rust_system::thread::{self, STACK_SIZE};

entry_point!(main, config = &rust_system::BOOTLOADER_CONFIG);

fn main(boot_info: &'static mut BootInfo) -> ! {
    rust_system::Kernel::init(boot_info);
    test_main();
    rust_system::hlt_loop()
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    rust_system::test_panic_handler(info)
}

#[test_case]
fn test_yield_without_other_threads() {
    assert_eq!(thread::ready_count(), 0);
    assert!(!thread::yield_now());
}

#[test_case]
fn test_spawn_and_join() {
    let counter = Arc::new(AtomicUsize::new(0));
    let handle = {
        let counter = counter.clone();
        thread::spawn(move || {
            counter.fetch_add(1, Relaxed);
        })
        .unwrap()
    };
    assert!(!handle.is_finished());
    handle.join();
    assert_eq!(counter.load(Relaxed), 1);
}

#[test_case]
fn test_threads_interleave() {
    let log = Arc::new(IrqSpinLock::new(Vec::new()));
    let handle = {
        let log = log.clone();
        thread::spawn(move || {
            log.lock().push("a1");
            thread::yield_now();
            log.lock().push("a2");
        })
        .unwrap()
    };
    log.lock().push("m1");
    thread::yield_now();
    log.lock().push("m2");
    handle.join();
    assert_eq!(*log.lock(), ["m1", "a1", "m2", "a2"]);
}

#[test_case]
fn test_thread_ids() {
    let main_id = thread::current_id();
    let seen = Arc::new(IrqSpinLock::new(None));
    let handle = {
        let seen = seen.clone();
        thread::spawn(move || *seen.lock() = Some(thread::current_id())).unwrap()
    };
    let id = handle.id();
    handle.join();
    assert_ne!(id, main_id);
    assert_eq!(*seen.lock(), Some(id));
    assert_eq!(thread::current_id(), main_id);
}

#[test_case]
fn test_round_robin() {
    let log = Arc::new(IrqSpinLock::new(Vec::new()));
    let handles: Vec<_> = (0..3)
        .map(|n| {
            let log = log.clone();
            thread::spawn(move || {
                for step in 0..2 {
                    log.lock().push((n, step));
                    thread::yield_now();
                }
            })
            .unwrap()
        })
        .collect();
    for handle in handles {
        handle.join();
    }
    assert_eq!(*log.lock(), [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)]);
}

#[test_case]
fn test_deep_stack() {
    thread::spawn(|| {
        let buffer = [0xA5u8; (STACK_SIZE as usize) * 3 / 4];
        assert_eq!(
            black_box(&buffer).iter().map(|&b| b as usize).sum::<usize>(),
            0xA5 * buffer.len()
        );
    })
    .unwrap()
    .join();
}

#[test_case]
fn test_stacks_are_reused() {
    let created = thread::stacks_created();
    for _ in 0..100 {
        thread::spawn(|| {}).unwrap().join();
    }
    assert_eq!(thread::stacks_in_use(), 0);
    assert!(thread::stacks_created() <= created + 1);

    let handles: Vec<_> = (0..20)
        .map(|_| {
            thread::spawn(|| {
                thread::yield_now();
            })
            .unwrap()
        })
        .collect();
    assert_eq!(thread::stacks_in_use(), 20);
    for handle in handles {
        handle.join();
    }
    assert_eq!(thread::stacks_in_use(), 0);
}

#[test_case]
fn test_threads_use_heap() {
    let handles: Vec<_> = (0..5)
        .map(|n| {
            thread::spawn(move || {
                let values = vec![n; 1000];
                thread::yield_now();
                assert!(values.iter().all(|&v| v == n));
            })
            .unwrap()
        })
        .collect();
    for handle in handles {
        handle.join();
    }
}
