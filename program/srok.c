/*
 * srok.c - a decoder-only transformer as a Solana program.
 *
 * Integer arithmetic only: 4-bit weights, i64 state, fixed-point scales
 * with 16 fractional bits. Freestanding: no syscalls, no libc, one
 * function. The weights sit in one account, a conversation in another.
 * RUN executes a given number of steps and the conversation account
 * keeps the position, so a token can span several transactions.
 *
 * Instruction data starts with a u64 tag:
 *
 *   0 RUN    model, conversation (writable)          u32 steps, u32 next step
 *   1 WRITE  model (writable), owner (signer)        u64 offset, then the bytes
 *   2 SEAL   model (writable), owner (signer)        freezes the weights; optional
 *                                                    32-byte mint and u64 minimum
 *   3 OPEN   conversation (writable), user (signer), model, [token account]
 *                                                    u64 n, then n tokens (u16)
 *   4 CLOSE  conversation (writable), user (signer, writable)  refunds the lamports
 *
 * Model and conversation must be owned by this program. The signer of the
 * initial WRITE to an empty account becomes its owner. OPEN binds the
 * conversation to one sealed model, and RUN refuses any other model. RUN is
 * permissionless: the result does not depend on the fee payer.
 *
 * A model sealed with a mint belongs to that coin. OPEN on it needs the
 * signer's token account for the mint with at least the minimum balance.
 * The token account is only read, there is no call into the token program.
 * Errors are returned as small integers, see the returns below and
 * docs/how-it-works.md.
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
/* a branch that is seldom taken; without it the checks of OPEN change the
   register allocation of the hot loops and a token costs about 1% more */
#define RARE(x) __builtin_expect(!!(x), 0)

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
    u64 sealed;                 /* 1: the weights are final           */
    u64 owner[4];               /* who may write until it is sealed   */
    u64 pad[2];
    u64 exp[256];               /* exp(-i/32), 12 bits                */
    u64 pos[T * D / 16];        /* position vectors, row by row       */
    u64 emb[V * D / 16];        /* word vectors, also the output      */
    layer_t layer[L];
    u64 coin[4];                /* mint of its coin, zero: no coin    */
    u64 min;                    /* least balance that may OPEN        */
} model_t;

typedef struct {
    u32 magic, pos, step, nprompt, ntok, done;
    u64 user[4];                /* who opened it                      */
    u16 tok[T + 8];             /* the text so far                    */
    i64 x[D];                   /* the running state of the word      */
    i64 a[D];                   /* scratch                            */
    i64 b[F];                   /* scratch                            */
    i64 best, besti;
    u64 kc[L][H][T / 16][HD];   /* keys: one u64 is 16 positions      */
    u64 vc[L][H][T][HD / 16];   /* values: one u64 is 16 numbers      */
    u64 model[4];               /* the model it was opened for        */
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
    while (r * r > s) r--;              /* now r is exactly the root, */
    while ((r + 1) * (r + 1) <= s) r++; /* rounded down               */
    if (r == 0) r = 1;
    i64 m = (i64)((32ULL << 16) / r);
    for (int i = 0; i < D; i += 4)
        UNROLL for (int j = 0; j < 4; j++)
            out[i + j] = clamp(scale(x[i + j], m), -63, 63);
}

/* ---- the steps ------------------------------------------------------ */

INL void embed(const model_t *m, session_t *s)
{
    u32 t = s->tok[s->pos];
    const u64 *e = m->emb + (t >> 4) * D;
    const u64 *p = m->pos + s->pos * (D / 16);
    u32 sh = (t & 15) * 4;
    for (int i = 0; i < D; i += 16) {
        u64 w = *p++;
        UNROLL for (int j = 0; j < 16; j++) {
            s->x[i + j] = ((i64)((e[i + j] >> sh) & 15) + (i64)(w & 15) - 16) * 256;
            w >>= 4;
        }
    }
}

INL void attention(const model_t *m, session_t *s, u32 l)
{
    const layer_t *w = &m->layer[l];
    u32 pos = s->pos, pg = pos >> 4, psh = (pos & 15) * 4;
    i64 *y = s->b;

    norm(s->x, s->a);

    matvec(w->k, s->a, D, y, D / 16);
    for (u32 h = 0; h < H; h++) {
        u64 *kc = s->kc[l][h][pg];
        for (int j = 0; j < HD; j += 4)
            UNROLL for (int i = 0; i < 4; i++) {
                u64 n = (u64)(clamp(scale(y[h * HD + j + i], w->mk), -8, 7) + 8);
                kc[j + i] = (kc[j + i] & ~(15ULL << psh)) | (n << psh);
            }
    }
    matvec(w->v, s->a, D, y, D / 16);
    for (u32 h = 0; h < H; h++) {
        u64 *vc = s->vc[l][h][pos];
        for (int g = 0; g < HD / 16; g++) {
            u64 p = 0;
            UNROLL for (int i = 15; i >= 0; i--)
                p = (p << 4) | (u64)(clamp(scale(y[h * HD + g * 16 + i], w->mv), -8, 7) + 8);
            vc[g] = p;
        }
    }
    matvec(w->q, s->a, D, y, D / 16);
    for (int i = 0; i < D; i += 4)
        UNROLL for (int j = 0; j < 4; j++)
            s->a[i + j] = clamp(scale(y[i + j], w->mq), -63, 63);

    /* y[0..T) scores, then shares that add up to at most 4095 */
    i64 *out = s->b + T;
    for (u32 h = 0; h < H; h++) {
        const i64 *q = s->a + h * HD;
        u64 off = 0;
        UNROLL for (int j = 0; j < HD; j++) off += (u64)q[j];
        off = off * 8 * ONES;
        for (u32 g = 0; g <= pg; g++)
            kernel(s->kc[l][h][g], q, HD, off, y + g * 16, 0);

        i64 top = y[0];
        for (u32 t = 1; t <= pos; t++) if (y[t] > top) top = y[t];
        u64 sum = 0;
        for (u32 t = 0; t <= pos; t++) {
            u64 i = (u64)((top - y[t]) * w->ms) >> 16;
            if (i > 255) i = 255;
            u64 e = m->exp[i];
            y[t] = (i64)e;
            sum += e;
        }
        u64 r = (4095ULL << 20) / sum, as = 0;
        for (u32 t = 0; t <= pos; t++) {
            u64 a = ((u64)y[t] * r) >> 20;
            y[t] = (i64)a;
            as += a;
        }
        /* sum over positions; a lane holds at most 4095 * 8 = 32760 */
        for (int g = 0; g < HD / 16; g++) {
            i64 *o = out + h * HD + g * 16;
#ifdef NAIVE
            for (int i = 0; i < 16; i++) {
                i64 z = 0;
                for (u32 t = 0; t <= pos; t++)
                    z += y[t] * ((i64)((s->vc[l][h][t][g] >> (4 * i)) & 15) - 8);
                o[i] = z;
            }
#else
            u64 a0 = -(as * 8 * ONES), a1 = a0, a2 = a0, a3 = a0;
            const u64 *vc = &s->vc[l][h][0][g];
            const i64 *a = y, *end = y + pos + 1;
            do {
                MACS(MAC(0, 0), vc, a)
                vc += HD / 16; a++;
            } while (a != end);
            const int add = 0;
            { i64 *out = o; LANES(a0, 0) LANES(a1, 1) LANES(a2, 2) LANES(a3, 3) }
#endif
        }
    }
    /* 4095 * 8 down to +-63 */
    for (int i = 0; i < D; i += 4)
        UNROLL for (int j = 0; j < 4; j++)
            s->a[i + j] = clamp((out[i + j] + 256) >> 9, -63, 63);
    matvec(w->o, s->a, D, y, D / 16);
    for (int i = 0; i < D; i += 4)
        UNROLL for (int j = 0; j < 4; j++) s->x[i + j] += scale(y[i + j], w->mo);
}

INL void feed_up(const model_t *m, session_t *s, u32 l)
{
    const layer_t *w = &m->layer[l];
    norm(s->x, s->a);
    matvec(w->up, s->a, D, s->b, F / 16);
    for (int i = 0; i < F; i += 4)
        UNROLL for (int j = 0; j < 4; j++)
            s->b[i + j] = clamp(scale(s->b[i + j], w->mu), 0, 63);
}

INL void feed_down(const model_t *m, session_t *s, u32 l)
{
    const layer_t *w = &m->layer[l];
    matvec(w->down, s->b, F, s->a, D / 16);
    for (int i = 0; i < D; i += 4)
        UNROLL for (int j = 0; j < 4; j++) s->x[i + j] += scale(s->a[i + j], w->md);
}

/* the next word is the one with the highest score; 1/8 of the words a step */
#define HEADS 8
INL void head(const model_t *m, session_t *s, u32 part)
{
    if (part == 0) { norm(s->x, s->a); s->best = -(1LL << 40); s->besti = 0; }
    const int n = V / HEADS;
    matvec(m->emb + part * n * (D / 16), s->a, D, s->b, n / 16);
    i64 best = s->best, bi = s->besti;
    for (int i = 0; i < n; i++)
        if (s->b[i] > best) { best = s->b[i]; bi = part * n + i; }
    s->best = best; s->besti = bi;
}

/* steps of one word: embed, then 3 per layer, then HEADS, if a word is due */
#define BODY (1 + 3 * L)

INL u64 run(const model_t *m, session_t *s, u32 n, u32 expect)
{
    if (m->magic != MAGIC || s->magic != MAGIC) return 2;
    if (m->d != D || m->l != L || m->v != V || m->sealed != 1) return 3;
    if (s->step != expect) return 4;
    if (s->done) return 5;
    for (; n && !s->done; n--) {
        u32 step = s->step, next = step + 1;
        if (step == 0) embed(m, s);
        else if (step < BODY) {
            u32 l = (step - 1) / 3, k = (step - 1) % 3;
            if (k == 0) attention(m, s, l);
            else if (k == 1) feed_up(m, s, l);
            else feed_down(m, s, l);
            if (step == BODY - 1 && s->pos + 1 < s->nprompt) { next = 0; s->pos++; }
        } else {
            head(m, s, step - BODY);
            if (step == BODY + HEADS - 1) {
                next = 0;
                s->pos++;
                s->tok[s->pos] = (u16)s->besti;
                s->ntok = s->pos + 1;
                if (s->besti == 0 || s->pos == T - 1) s->done = 1;
            }
        }
        s->step = next;
    }
    return 0;
}

#ifdef __bpf__
/* one account as the Solana runtime lays it out in memory */
typedef struct {
    u8  dup, signer, writable, exec;
    u32 pad;
    u64 key[4], owner[4], lamports, len;
    u8  data[];
} acct_t;

INL const u8 *after(const acct_t *a)
{
    return (const u8 *)(((u64)a->data + a->len + 10240 + 7) & ~7ULL) + 8;
}
INL int same(const u64 *a, const u64 *b)
{
    return a[0] == b[0] && a[1] == b[1] && a[2] == b[2] && a[3] == b[3];
}

enum { RUN, WRITE, SEAL, OPEN, CLOSE };
#define HEADER 72               /* bytes of model_t before the weights */
#define WEND (sizeof(model_t) - 40) /* end of the weights: coin, min follow */

/* SPL Token (TokenkegQ...) or Token-2022 (TokenzQd...), as four u64 */
INL int token_program(const u64 *k)
{
    return (k[0] == 0x93A165D7E1F6DD06ULL && k[1] == 0xAC79EBCE46E1CBD9ULL &&
            k[2] == 0x91375B5FED85B41CULL && k[3] == 0xA900FF7E85F58C3AULL) ||
           (k[0] == 0xDE8F75EEE1F6DD06ULL && k[1] == 0xDACD6CE4BC5D4218ULL &&
            k[2] == 0x270DB9834DFC1AB6ULL && k[3] == 0xFC8BA1D828F9BDFEULL);
}

__attribute__((section(".text"))) u64 entrypoint(u8 *in)
{
    u64 na = *(const u64 *)in;
    if (na < 2 || na > 4) return 1;
    acct_t *a = (acct_t *)(in + 8);
    if (a->dup != 0xff) return 1;
    acct_t *b = (acct_t *)after(a);
    if (b->dup != 0xff) return 1;
    const u8 *p = after(b);

    if (RARE(na > 2)) {
        /* OPEN: conversation, user, model, and a token account for a coin */
        acct_t *c = (acct_t *)p, *d = 0;
        if (c->dup != 0xff) return 1;
        p = after(c);
        if (na > 3) {
            d = (acct_t *)p;
            if (d->dup != 0xff) return 1;
            p = after(d);
        }
        u64 len = *(const u64 *)p;
        if (len < 16 || (len & 7)) return 12;
        const u64 *arg = (const u64 *)(p + 8);
        const u64 *id = (const u64 *)(p + 8 + len);
        if (arg[0] != OPEN) return 1;
        if (!same(a->owner, id) || !same(c->owner, id)) return 13;
        if (!a->writable || !b->signer) return 14;
        if (a->len != sizeof(session_t)) return 11;
        session_t *s = (session_t *)a->data;
        if (s->magic != 0 && (s->magic != MAGIC || !same(s->user, b->key))) return 30;
        if (c->len != sizeof(model_t)) return 10;
        const model_t *m = (const model_t *)c->data;
        if (m->magic != MAGIC) return 2;
        if (m->sealed != 1) return 3;
        if (m->coin[0] | m->coin[1] | m->coin[2] | m->coin[3]) {
            /* token account: mint 0..31, owner 32..63, amount 64..71, state 108;
               Token-2022 appends a type byte (2: account) and extensions */
            if (!d) return 40;
            if (!token_program(d->owner) || d->len < 165 || d->len == 355) return 41;
            if (d->len > 165 && d->data[165] != 2) return 41;
            if (d->data[108] != 1 && d->data[108] != 2) return 41;
            const u64 *t = (const u64 *)d->data;
            if (!same(t, m->coin)) return 42;
            if (!same(t + 4, b->key)) return 43;
            if (t[8] < m->min) return 44;
        }
        u64 n = arg[1];
        if (n < 1 || n >= T || len < 16 + ((2 * n + 7) & ~7ULL)) return 31;
        const u16 *t = (const u16 *)(arg + 2);
        for (u64 i = 0; i < n; i++) {
            if (t[i] >= V) return 32;
            s->tok[i] = t[i];
        }
        s->magic = MAGIC; s->pos = 0; s->step = 0; s->done = 0;
        s->nprompt = (u32)n; s->ntok = (u32)n;
        UNROLL for (int i = 0; i < 4; i++) s->user[i] = b->key[i];
        UNROLL for (int i = 0; i < 4; i++) s->model[i] = c->key[i];
        return 0;
    }

    u64 len = *(const u64 *)p;
    if (len < 8 || (len & 7)) return 12;
    const u64 *arg = (const u64 *)(p + 8);
    const u64 *id = (const u64 *)(p + 8 + len);
    if (!same(a->owner, id)) return 13;
    u64 what = arg[0];

    if (what == RUN) {
        if (len != 16 || a->len != sizeof(model_t)) return 10;
        if (!same(b->owner, id) || b->len != sizeof(session_t) || !b->writable) return 11;
        session_t *s = (session_t *)b->data;
        if (RARE(s->magic == MAGIC && !same(s->model, a->key))) return 6;
        const u32 *n = (const u32 *)(arg + 1);
        return run((const model_t *)a->data, s, n[0], n[1]);
    }
    if (what == OPEN) return 1;
    if (!a->writable || !b->signer) return 14;

    if (what == WRITE || what == SEAL) {
        if (a->len != sizeof(model_t)) return 10;
        model_t *m = (model_t *)a->data;
        if (m->magic == 0) {
            m->magic = MAGIC; m->d = D; m->l = L; m->v = V;
            UNROLL for (int i = 0; i < 4; i++) m->owner[i] = b->key[i];
        }
        if (m->magic != MAGIC || !same(m->owner, b->key)) return 20;
        if (m->sealed) return 21;
        if (what == SEAL) {
            if (len == 48) {
                /* a coin: its mint, and the least balance, at least 1 */
                if (!(arg[1] | arg[2] | arg[3] | arg[4]) || !arg[5]) return 23;
                UNROLL for (int i = 0; i < 4; i++) m->coin[i] = arg[1 + i];
                m->min = arg[5];
            } else if (len != 8) return 12;
            m->sealed = 1;
            return 0;
        }
        if (len < 24) return 12;
        u64 off = arg[1], n = (len - 16) / 8;
        if ((off & 7) || off < HEADER || off > WEND || n > (WEND - off) / 8) return 22;
        u64 *to = (u64 *)(a->data + off);
        for (u64 i = 0; i < n; i++) to[i] = arg[2 + i];
        return 0;
    }
    if (what == CLOSE) {
        if (a->len != sizeof(session_t)) return 11;
        session_t *s = (session_t *)a->data;
        if (s->magic != 0 && (s->magic != MAGIC || !same(s->user, b->key))) return 30;
        if (len != 8 || s->magic != MAGIC || !b->writable) return 33;
        b->lamports += a->lamports;
        a->lamports = 0;
        s->magic = 0;
        return 0;
    }
    return 2;
}
#else
u64 srok_run(const void *m, void *s, u32 n, u32 expect) { return run(m, s, n, expect); }
u64 srok_model_size(void) { return sizeof(model_t); }
u64 srok_session_size(void) { return sizeof(session_t); }
#endif
