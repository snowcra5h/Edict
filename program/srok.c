/*
 * srok.c - a small language model that runs inside a Solana program.
 *
 * Whole numbers only. Weights are 4 bits. No system calls, no library.
 * One instruction runs a given number of steps and leaves the rest of the
 * work in the session account, so a word can be spread over transactions.
 *
 * accounts: 0 model   (read only, owned by this program)
 *           1 session (writable, owned by this program)
 * data:     u32 steps to run, u32 step number expected at the start
 */
typedef unsigned char      u8;
typedef unsigned short     u16;
typedef unsigned int       u32;
typedef unsigned long long u64;
typedef long long          i64;

#ifndef D
#define D   128                 /* width                  */
#define L   5                   /* layers                 */
#define V   1024                /* vocabulary             */
#endif
#define F   (4 * D)             /* feed-forward width     */
#define T   128                 /* context, in tokens     */
#define HD  32                  /* width of one head      */
#define H   (D / HD)

#define INL static inline __attribute__((always_inline))
#define UNROLL _Pragma("clang loop unroll(full)")

#define MASK  0x000F000F000F000FULL
#define ONES  0x0001000100010001ULL
#define MAGIC 0x4B4F5253U

/* ---- layout -------------------------------------------------------- */

typedef struct {
    i64 mq, mk, mv, mo, mu, md; /* output scales, 16 fractional bits  */
    i64 ms;                     /* score scale                        */
    i64 pad;
    u64 q[D * D / 16];
    u64 k[D * D / 16];
    u64 v[D * D / 16];
    u64 o[D * D / 16];
    u64 up[F * D / 16];
    u64 down[D * F / 16];
} layer_t;

typedef struct {
    u32 magic, d, l, v;
    u64 pad[7];
    u64 exp[256];               /* exp(-i/32), 12 bits                */
    u64 pos[T * D / 16];        /* position vectors, row by row       */
    u64 emb[V * D / 16];        /* word vectors, also the output      */
    layer_t layer[L];
} model_t;

typedef struct {
    u32 magic, pos, step, nprompt, ntok, pad;
    u16 tok[T + 8];
    i64 x[D];                   /* the running state of the word      */
    i64 a[D];                   /* scratch                            */
    i64 b[F];                   /* scratch                            */
    i64 best, besti;
    u64 kc[L][H][T / 16][HD];   /* keys: one u64 is 16 positions      */
    u64 vc[L][H][T][HD / 16];   /* values: one u64 is 16 numbers      */
} session_t;

/* ---- the kernel ---------------------------------------------------- */

/*
 * 16 outputs times n inputs, n <= 64. A u64 of W holds 16 weights, stored as
 * w + 8. Four lanes of 16 bits are added up with one multiplication. A lane
 * cannot overflow: |x| <= 63, |w| <= 8, 64 inputs: 63 * 8 * 64 = 32256.
 * off is 8 * sum(x) in every lane, it removes the + 8.
 */
#if defined(__bpf__) && !defined(NAIVE)
/*
 * One input times 16 weights, 20 units. Written out because the compiler
 * reloads the mask every time. Uses all ten registers.
 */
#define MAC(wo, xo)                                                     \
    "%[w] = *(u64 *)(%[W] + " #wo ")\n"                                 \
    "%[v] = *(u64 *)(%[x] + " #xo ")\n"                                 \
    "%[t] = %[w]\n %[t] &= %[m]\n %[t] *= %[v]\n %[a0] += %[t]\n"       \
    "%[w] >>= 4\n"                                                      \
    "%[t] = %[w]\n %[t] &= %[m]\n %[t] *= %[v]\n %[a1] += %[t]\n"       \
    "%[w] >>= 4\n"                                                      \
    "%[t] = %[w]\n %[t] &= %[m]\n %[t] *= %[v]\n %[a2] += %[t]\n"       \
    "%[w] >>= 4\n"                                                      \
    "%[w] &= %[m]\n %[w] *= %[v]\n %[a3] += %[w]\n"
#define MACS(code, wp, xp)                                              \
    {                                                                   \
        u64 w_, v_, t_;                                                 \
        __asm__ volatile(code                                           \
            : [a0] "+r"(a0), [a1] "+r"(a1), [a2] "+r"(a2), [a3] "+r"(a3), \
              [w] "=&r"(w_), [v] "=&r"(v_), [t] "=&r"(t_)               \
            : [W] "r"(wp), [x] "r"(xp), [m] "r"(MASK) : "memory");      \
    }
#endif

INL void kernel(const u64 *W, const i64 *x, int n, u64 off, i64 *out, int add)
{
#ifdef NAIVE
    for (int i = 0; i < 16; i++) {
        i64 s = 0;
        for (int j = 0; j < n; j++)
            s += x[j] * ((i64)((W[j] >> (4 * i)) & 15) - 8);
        out[i] = add ? out[i] + s : s;
    }
    (void)off;
#else
    u64 a0 = -off, a1 = -off, a2 = -off, a3 = -off;
    const i64 *end = x + n;
    do {
        MACS(MAC(0, 0) MAC(8, 8) MAC(16, 16) MAC(24, 24)
             MAC(32, 32) MAC(40, 40) MAC(48, 48) MAC(56, 56), W, x)
        W += 8; x += 8;
    } while (x != end);
#define LANES(acc, i)                                                   \
    UNROLL for (int l = 0; l < 4; l++) {                                \
        i64 s = (i64)(acc << 48) >> 48;                                 \
        acc = (u64)((i64)(acc - (u64)s) >> 16);                         \
        out[i + 4 * l] = add ? out[i + 4 * l] + s : s;                  \
    }
    LANES(a0, 0) LANES(a1, 1) LANES(a2, 2) LANES(a3, 3)
#endif
}

/* y = W x, for 16-output groups [g0, g1) and nin inputs */
INL void matvec(const u64 *W, const i64 *x, int nin, i64 *y, int ng)
{
    for (int c = 0; c < nin; c += 64) {
        u64 s = 0;
        for (int j = 0; j < 64; j += 8)
            UNROLL for (int i = 0; i < 8; i++) s += (u64)x[c + j + i];
        s = s * 8 * ONES;
        const u64 *w = W + c;
        i64 *o = y;
        for (int g = 0; g < ng; g++) {
            if (c == 0) kernel(w, x + c, 64, s, o, 0);
            else        kernel(w, x + c, 64, s, o, 1);
            w += nin; o += 16;
        }
    }
}

INL i64 scale(i64 v, i64 m) { return (v * m + 32768) >> 16; }
INL i64 clamp(i64 v, i64 lo, i64 hi)
{
    if (v > hi) v = hi;
    if (v < lo) v = lo;
    return v;
}

/* bring x to a fixed size: out = x / rms(x), 32 is one, cut at +-63 */
INL void norm(const i64 *x, i64 *out)
{
    u64 s = 1;
    for (int i = 0; i < D; i += 8)
        UNROLL for (int j = 0; j < 8; j++) s += (u64)(x[i + j] * x[i + j]);
    s /= D;
    u64 r = 1;
    while (r * r < s) r <<= 1;
    UNROLL for (int i = 0; i < 5; i++) r = (r + s / r) >> 1;
    if (r == 0) r = 1;
    i64 m = (i64)((32ULL << 16) / r);
    for (int i = 0; i < D; i += 4)
        UNROLL for (int j = 0; j < 4; j++)
            out[i + j] = clamp(scale(x[i + j], m), -63, 63);
}
