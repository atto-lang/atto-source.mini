/* Signed values travel as two's-complement bit patterns. All arithmetic
   uses unsigned C operations, including the magnitude of INT64_MIN. */
typedef unsigned long long word;
_Static_assert(__CHAR_BIT__==8 && sizeof(word)==8 && sizeof(void*)==MINI_ABI_BYTES && sizeof(int)==MINI_ABI_BYTES,"Mini ABI");
#define SIGN (1ULL<<63)
static inline int add(word a, word b, word *out) {
    word r=a+b;
    if ((a^r)&(b^r)&SIGN) return 1;
    *out=r; return 0;
}
static inline int sub(word a, word b, word *out) {
    word r=a-b;
    if ((a^r)&(a^b)&SIGN) return 1;
    *out=r; return 0;
}
static inline word mag(word v) { return v&SIGN ? -v : v; }
static inline int mul(word a, word b, word *out) {
    word sign=(a^b)&SIGN, x=mag(a), y=mag(b), r=0;
    word limit=sign ? SIGN : SIGN-1;
    while (y) {
        if (y&1) {
            if (x>limit-r) return 1;
            r+=x;
        }
        y>>=1;
        if (y && x>(limit>>1)) return 1;
        x<<=1;
    }
    *out=sign ? -r : r; return 0;
}
static inline int divide(word a, word b, word *out) {
    if (!b) return 2;
    if (a==SIGN && b==~0ULL) return 1;
    word x=mag(a), y=mag(b), r=0, q=0;
    for (unsigned i=0;i<64;i++) {
        r=(r<<1)|(x>>63); x<<=1; q<<=1;
        if (r>=y) { r-=y; q|=1; }
    }
    *out=((a^b)&SIGN) ? -q : q; return 0;
}
