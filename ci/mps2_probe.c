/* QEMU-only probe. Report one byte through the CMSDK UART0. */
typedef unsigned long long word;
extern int atto_mini_eval(const word *, word *);
volatile unsigned initial = 0x12345678;
volatile unsigned irq_count;
volatile unsigned svc_count;
void IRQ0_Handler(void) { ++irq_count; }
void SVC_Handler(void) { ++svc_count; }

static __attribute__((noreturn)) void finish(unsigned code) {
    volatile unsigned *uart = (volatile unsigned *)0x40004000;
    uart[4] = 16; /* baud divisor */
    uart[2] = 1;  /* enable TX */
    uart[0] = '0' + code;
    for (;;) {}
}

void mini_board_main(void) {
    if (initial != 0x12345678 || irq_count || svc_count) finish(1);
    asm volatile("svc #0" ::: "memory");
    if (svc_count != 1) finish(2);
    *(volatile unsigned *)0xe000e100 = 1; /* NVIC enable IRQ0 */
    *(volatile unsigned *)0xe000e200 = 1; /* pend IRQ0 */
    asm volatile("dsb; isb" ::: "memory");
    if (irq_count != 1) finish(3);

    word input[] = {9007199254740993ULL, 1, 2, 3};
    word out = 0;
    if (atto_mini_eval(input, &out) || out != 13510798882111491ULL) finish(4);
    input[2] = 0;
    if (atto_mini_eval(input, &out) != 2 || out != 13510798882111491ULL) finish(5);
    input[0] = 0x7fffffffffffffffULL;
    if (atto_mini_eval(input, &out) != 1 || out != 13510798882111491ULL) finish(6);
    finish(0);
}
