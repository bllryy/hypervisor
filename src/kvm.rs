use std::{
    ffi::c_void,
    num::NonZeroUsize,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    ptr::NonNull,
};

use kvm_bindings::{kvm_regs, kvm_run, kvm_sregs, kvm_userspace_memory_region};
use nix::{
    fcntl::{open, OFlag},
    sys::{
        mman::{self, MapFlags, ProtFlags},
        stat::Mode,
    },
};

// KVM ioctl wrappers
nix::ioctl_write_int!(kvm_create_vm, 0xAE, 0x01);
nix::ioctl_write_int!(kvm_create_vcpu, 0xAE, 0x41);
nix::ioctl_none!(kvm_get_vcpu_mmap_size, 0xAE, 0x04);
nix::ioctl_write_ptr!(kvm_set_user_memory_region, 0xAE, 0x46, kvm_userspace_memory_region);
nix::ioctl_read!(kvm_get_sregs, 0xAE, 0x83, kvm_sregs);
nix::ioctl_write_ptr!(kvm_set_sregs, 0xAE, 0x84, kvm_sregs);
nix::ioctl_write_ptr!(kvm_set_regs, 0xAE, 0x82, kvm_regs);
nix::ioctl_none!(kvm_run_ioctl, 0xAE, 0x80);

pub struct WrappedAutoFree<T: Copy, F: FnOnce(T)> {
    value: T,
    cleanup: Option<F>,
}

impl<T: Copy, F: FnOnce(T)> WrappedAutoFree<T, F> {
    pub fn new(value: T, cleanup: F) -> Self {
        Self {
            value,
            cleanup: Some(cleanup),
        }
    }
}

impl<T: Copy, F: FnOnce(T)> std::ops::Deref for WrappedAutoFree<T, F> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T: Copy, F: FnOnce(T)> Drop for WrappedAutoFree<T, F> {
    fn drop(&mut self) {
        if let Some(f) = self.cleanup.take() {
            f(self.value);
        }
    }
}

pub struct Kvm {
    kvm: OwnedFd,
    vm: OwnedFd,
    vcpu: OwnedFd,
    kvm_run: WrappedAutoFree<*mut kvm_run, Box<dyn FnOnce(*mut kvm_run)>>,
}

impl Kvm {
    pub fn new() -> Result<Self, std::io::Error> {
        let kvm = open("/dev/kvm", OFlag::O_RDWR, Mode::empty())?;

        let vm = unsafe { OwnedFd::from_raw_fd(kvm_create_vm(kvm.as_raw_fd(), 0)?) };
        let vcpu = unsafe { OwnedFd::from_raw_fd(kvm_create_vcpu(vm.as_raw_fd(), 0)?) };

        let mmap_size = NonZeroUsize::new(
            unsafe { kvm_get_vcpu_mmap_size(kvm.as_raw_fd())? }
                .try_into()
                .expect("mmap_size too big for usize"),
        )
        .expect("mmap_size is zero");

        let kvm_run = WrappedAutoFree::new(
            unsafe {
                mman::mmap(
                    None,
                    mmap_size,
                    ProtFlags::PROT_READ | ProtFlags::PROT_WRITE,
                    MapFlags::MAP_SHARED,
                    &vcpu,
                    0,
                )?
                .as_ptr() as *mut kvm_run
            },
            Box::new(move |map: *mut kvm_run| unsafe {
                mman::munmap(NonNull::new_unchecked(map as *mut c_void), mmap_size.get())
                    .expect("failed to unmap kvm_run");
            }) as _,
        );

        Ok(Self {
            kvm,
            vm,
            vcpu,
            kvm_run,
        })
    }

    pub fn set_user_memory_region(
        &self,
        guest_phys_addr: u64,
        memory_size: usize,
        userspace_addr: u64,
    ) -> Result<(), std::io::Error> {
        let region = kvm_userspace_memory_region {
            slot: 0,
            flags: 0,
            guest_phys_addr,
            memory_size: memory_size as u64,
            userspace_addr,
        };
        unsafe { kvm_set_user_memory_region(self.vm.as_raw_fd(), &region)? };
        Ok(())
    }

    pub fn get_vcpu_sregs(&self) -> Result<kvm_sregs, std::io::Error> {
        let mut sregs = kvm_sregs::default();
        unsafe { kvm_get_sregs(self.vcpu.as_raw_fd(), &mut sregs)? };
        Ok(sregs)
    }

    pub fn set_vcpu_sregs(&self, regs: &kvm_sregs) -> Result<(), std::io::Error> {
        unsafe { kvm_set_sregs(self.vcpu.as_raw_fd(), regs)? };
        Ok(())
    }

    pub fn set_vcpu_regs(&self, regs: &kvm_regs) -> Result<(), std::io::Error> {
        unsafe { kvm_set_regs(self.vcpu.as_raw_fd(), regs)? };
        Ok(())
    }

    pub fn run(&self) -> Result<*const kvm_run, std::io::Error> {
        unsafe { kvm_run_ioctl(self.vcpu.as_raw_fd())? };
        Ok(*self.kvm_run as _)
    }
}