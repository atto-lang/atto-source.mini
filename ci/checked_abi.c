/* Test-only freestanding caller for divide(a+b,c)*d. */
typedef long long i64;
extern int atto_mini_eval(i64, i64, i64, i64, i64 *);
static int check(i64 a, i64 b, i64 c, i64 d, int expected, i64 value) {
    const i64 sentinel = 0x1122334455667788LL;
    i64 out = sentinel;
    int status = atto_mini_eval(a, b, c, d, &out);
    return status == expected && out == (expected ? sentinel : value);
}
#ifdef __x86_64__
__attribute__((force_align_arg_pointer))
#endif
void _start(void) {
    const i64 max = 9223372036854775807LL;
    int failed = !(check(-23, 2, 2, 3, 0, -30) &&
                   check(max, 0, 1, 1, 0, max) &&
                   check(max, 1, 1, 1, 1, 0) &&
                   check(-max-1, 0, -1, 1, 1, 0) &&
                   check(7, 0, 0, 1, 2, 0) &&
                   check(max, 0, 1, 2, 1, 0));
#ifdef __aarch64__
    register long code __asm__("x0") = failed;
    register long syscall_no __asm__("x8") = 93;
    __asm__ volatile("svc #0" :: "r"(code), "r"(syscall_no) : "memory");
#else
    __asm__ volatile("syscall" :: "a"(60L), "D"((long)failed) : "rcx", "r11", "memory");
#endif
    __builtin_trap();
}
