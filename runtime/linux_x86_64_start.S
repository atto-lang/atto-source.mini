/* Freestanding process entry for the Mini checked-result ABI.
 * atto_mini_eval(..., out_i64*) returns status in EAX and writes output only
 * on success. With zero source parameters, the output pointer is the first arg.
 */
.text
.globl _start
.type _start,@function
_start:
    andq $-16, %rsp
    subq $16, %rsp
    movq %rsp, %rdi
    call atto_mini_eval
    testl %eax, %eax
    jne .Lruntime_error
    movq (%rsp), %rdi
    jmp .Lexit
.Lruntime_error:
    movl $99, %edi
.Lexit:
    movl $60, %eax
    syscall
    ud2
.size _start, .-_start
.section .note.GNU-stack,"",@progbits
