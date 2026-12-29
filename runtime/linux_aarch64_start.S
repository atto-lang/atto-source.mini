/* Linux AArch64, zero source arguments. Only read the result on success. */
.text
.global _start
.type _start,%function
_start:
    sub sp, sp, #16
    mov x0, sp
    bl atto_mini_eval
    cbnz w0, .Lerror
    ldr x0, [sp]
    b .Lexit
.Lerror:
    mov x0, #99
.Lexit:
    mov x8, #93
    svc #0
    brk #0
.size _start, .-_start
.section .note.GNU-stack,"",%progbits
