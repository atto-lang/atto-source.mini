.text
.globl _start
.type _start,@function
_start:
    andq $-16, %rsp
    subq $16, %rsp
    movabsq $0x1122334455667788, %rax
    movq %rax, (%rsp)
    movq $42, %rdi
    movq $5, %rsi
    movq %rsp, %rdx
    call atto_mini_eval
    testl %eax, %eax
    jne .Lfail
    cmpq $10, (%rsp)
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
