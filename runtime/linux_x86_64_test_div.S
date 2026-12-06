.text
.globl _start
.type _start,@function
_start:
    andq $-16, %rsp
    subq $16, %rsp
    movabsq $0x1122334455667788, %rax
    movq %rax, (%rsp)
    movq $1, %rdi
    xorl %esi, %esi
    movq %rsp, %rdx
    call atto_mini_eval
    cmpl $2, %eax
    jne .Lfail
    movabsq $0x1122334455667788, %rax
    cmpq %rax, (%rsp)
    jne .Lfail

    # Signed MIN / -1 must return overflow status rather than trap.
    movabsq $0x1122334455667788, %rax
    movq %rax, (%rsp)
    movabsq $0x8000000000000000, %rdi
    movq $-1, %rsi
    movq %rsp, %rdx
    call atto_mini_eval
    cmpl $1, %eax
    jne .Lfail
    movabsq $0x1122334455667788, %rax
    cmpq %rax, (%rsp)
    jne .Lfail

    xorl %edi, %edi
    jmp .Lexit
.Lfail:
    movl $1, %edi
.Lexit:
    movl $60, %eax
    syscall
    ud2
.size _start, .-_start
.section .note.GNU-stack,"",@progbits
