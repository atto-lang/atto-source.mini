/* QEMU virt test device. Exit with a distinct code for every failed check. */
typedef unsigned long long word;
volatile unsigned initial = 0x12345678;
volatile unsigned trap_count;
static __attribute__((noreturn)) void finish(unsigned code) {
    *(volatile unsigned *)0x100000 = code ? ((code + 10) << 16) | 0x3333 : 0x5555;
    for (;;) {}
}
void unexpected_trap(void) { finish(7); }
#if __riscv_xlen == 32
extern int atto_mini_eval(const word *, word *);
#define EVAL() atto_mini_eval(a, &out)
#else
extern int atto_mini_eval(word, word, word, word, word *);
#define EVAL() atto_mini_eval(a[0], a[1], a[2], a[3], &out)
#endif
void mini_board_main(void) {
    if (initial != 0x12345678 || trap_count) finish(1);
    asm volatile("ecall" ::: "memory");
    if (trap_count != 1) finish(2);
    static word a[] = {9007199254740993ULL, 1, 2, 3};
    word out = 0;
    if (EVAL() || out != 13510798882111491ULL) finish(3);
    a[2] = 0;
    if (EVAL() != 2 || out != 13510798882111491ULL) finish(4);
    a[0] = 0x7fffffffffffffffULL;
    if (EVAL() != 1 || out != 13510798882111491ULL) finish(5);
#ifdef BAD_INSTRUCTION
    asm volatile(".word 0");
    finish(6);
#endif
    finish(0);
}
