[BITS 16]
[ORG 0x0000]

mov dx, 0x3f8
mov bx, message

loop:
    mov al, [bx]
    cmp al, 0
    je end
    out dx, al
    inc bx
    jmp loop

end:
    hlt

message:
    db "Hello KVM!", 0