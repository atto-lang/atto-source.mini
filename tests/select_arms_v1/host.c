/* Calls one Mini guest and prints its result. atto_mini_eval returns 0 and
 * writes *out on success; any other status is a guest fault. */
#include <stdio.h>
extern int atto_mini_eval(long long *);
int main(void) {
    long long out = 0;
    int status = atto_mini_eval(&out);
    if (status) {
        fprintf(stderr, "mini fault status %d\n", status);
        return 1;
    }
    printf("%lld\n", out);
    return 0;
}
