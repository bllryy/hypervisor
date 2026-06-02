use std::{env, ffi::c_void, fs::File, io::Read, num::NonZeroUsize, os::fd::BorrowedFd, ptr::NonNull};

use kvm_bindings::{kvm_regs, kvm_sregs, KVM_EXIT_HLT, KVM_EXIT_IO};
use nix::sys::mman::{self, MapFlags, ProtFlags};

mod kvm;
use kvm::WrappedAutoFree;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const MAP_SIZE: usize = 0x1000;

    let path = env::args().nth(1).expect("no argument passed");
    let mut code = Vec::new();
    File::open(&path)?.read_to_end(&mut code)?;
    assert!(!code.is_empty(), "Binary file is empty");

    let kvm = kvm::Kvm::new()?;

    let mapping = WrappedAutoFree::new(
        unsafe {
            mman::mmap(
                None,
                NonZeroUsize::new(MAP_SIZE).expect("mapping size is zero"),
                ProtFlags::PROT_READ | ProtFlags::PROT_WRITE,
                MapFlags::MAP_ANONYMOUS | MapFlags::MAP_PRIVATE, // private is simpler
                BorrowedFd::borrow_raw(-1),
                0,
            )?
            .as_ptr()
        },
        |map: *mut c_void| unsafe {
            let _ = mman::munmap(NonNull::new_unchecked(map), MAP_SIZE);
        },
    );

    // Copy guest code to physical address 0
    assert!(code.len() < MAP_SIZE);
    unsafe {
        std::ptr::copy_nonoverlapping(code.as_ptr(), *mapping as *mut _, code.len());
    }

    // Setup memory region for the guest (slot 0, physical address 0)
    kvm.set_user_memory_region(0, MAP_SIZE, *mapping as u64)?;

    // Configure CPU for 16-bit real mode
    let mut sregs = kvm.get_vcpu_sregs()?;

    // Clear protection bit (CR0.PE = 0) for real mode
    sregs.cr0 = 0x10; // just TS bit, no PE
    sregs.cr4 = 0;
    sregs.efer = 0;

    // Code segment: base 0, 16‑bit, limit 64KB
    sregs.cs.base = 0;
    sregs.cs.selector = 0;
    sregs.cs.limit = 0xffff;
    sregs.cs.g = 0;      // granularity = bytes
    sregs.cs.db = 0;     // 16‑bit mode
    sregs.cs.present = 1;
    sregs.cs.type_ = 11; // code segment (execute/read) – note `type_` not `type`
    sregs.cs.s = 1;

    // Data segments: flat, 16‑bit, base 0
    for seg in [
        &mut sregs.ds,
        &mut sregs.es,
        &mut sregs.fs,
        &mut sregs.gs,
        &mut sregs.ss,
    ] {
        seg.base = 0;
        seg.selector = 0;
        seg.limit = 0xffff;
        seg.g = 0;
        seg.db = 0;
        seg.present = 1;
        seg.s = 1;
    }

    kvm.set_vcpu_sregs(&sregs)?;

    // General purpose registers: start at RIP = 0, enable basic execution
    let regs = kvm_regs {
        rflags: 1 << 1, // bit 1 must be set
        rip: 0,
        ..Default::default()
    };
    kvm.set_vcpu_regs(&regs)?;

    println!("Entering VM loop...\n");

    loop {
        let kvm_run = kvm.run()?;
        unsafe {
            match (*kvm_run).exit_reason {
                KVM_EXIT_HLT => {
                    println!("\nGuest halted.");
                    break;
                }
                KVM_EXIT_IO => {
                    let io = (*kvm_run).__bindgen_anon_1.io;
                    if io.direction == 1 && io.size == 1 {
                        let data = *((kvm_run as *const u8).add(io.data_offset as usize));
                        println!("Port: {:#x}, Char: {}", io.port, data as char);
                    }
                }
                r => panic!("Unhandled exit reason: {}", r),
            }
        }
    }

    Ok(())
}