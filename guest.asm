bits 16
org 0x0000

start:
    mov si, msg
.loop:
    lodsb           ; load byte at [si] into al, advance si
    test al, al     ; null terminator = done
    jz .halt
    mov dx, 0x3f8   ; COM1 serial port
    out dx, al
    jmp .loop
.halt:
    hlt

msg: db "Hello, KVM!", 0
