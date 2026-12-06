/* Stage-0 process entry; no libc or managed runtime.
 * The Linux process exit ABI exposes only the low eight bits of the result.
 * This is a test-profile convention, not a normative Atto error ABI.
 */
.text
.globl _start
.type _start,@function
_start:
    andq $-16, %rsp
    call atto_mini_guest_main
    movq %rax, %rdi
    movl $60, %eax
    syscall
    ud2
.size _start, .-_start
.section .note.GNU-stack,"",@progbits
