Obtain a handle to the KVM subsystem (/dev/kvm)

Issue a KVM_CREATE_VM ioctl on the handle to obtain a VM handle, i.e. a VM with no memory or vCPUs

Issue a KVM_CREATE_VCPU ioctl on the VM handle to obtain a vCPU handle, responsible for actually executing the code

Associate a shared memory region for communication with the guest, to the vCPU handle (KVM_GET_VCPU_MMAP_SIZE + mmap)

Associate another memory region with the guest containing the code to be executed, using the KVM_SET_USER_MEMORY_REGION ioctl

Setup the guest's vCPU registers to execute the code, making progress on the execution by issuing the KVM_RUN ioctl

```sudo usermod -aG kvm $USER```

```            vCPU
          /
KVM -> VM
          \
            Memory

```
# hypervisor
