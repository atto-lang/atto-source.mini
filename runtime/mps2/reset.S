.syntax unified
.cpu cortex-m4
.thumb
.section .vectors,"a",%progbits
.balign 256
.word _stack_top, Reset_Handler, Default_Handler, Default_Handler
.word Default_Handler, Default_Handler, Default_Handler
.word 0, 0, 0, 0
.word SVC_Handler, Default_Handler, 0, Default_Handler, Default_Handler
.word IRQ0_Handler
.rept 31
.word Default_Handler
.endr

.section .text.boot,"ax",%progbits
.global Reset_Handler
.thumb_func
Reset_Handler:
    cpsid i
    ldr r0, =_data_load
    ldr r1, =_data_start
    ldr r2, =_data_end
1:  cmp r1, r2
    bhs 2f
    ldr r3, [r0], #4
    str r3, [r1], #4
    b 1b
2:  ldr r1, =_bss_start
    ldr r2, =_bss_end
    movs r3, #0
3:  cmp r1, r2
    bhs 4f
    str r3, [r1], #4
    b 3b
4:  dsb
    cpsie i
    isb
    bl mini_board_main
.global Default_Handler
.thumb_func
Default_Handler:
    cpsid i
    b .
.weak IRQ0_Handler, SVC_Handler
.thumb_set IRQ0_Handler, Default_Handler
.thumb_set SVC_Handler, Default_Handler
