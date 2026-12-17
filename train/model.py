"""The model, trained with the same whole numbers the Solana program uses.

Every value that the program rounds is rounded here too. The gradient walks
past the rounding (straight-through), so the weights learn to live with it.
See program/srok.c for the other side.
"""
import math

import torch
import torch.nn as nn
import torch.nn.functional as F

T = 128
HD = 32
STEP = 0.335                     # 4-bit step, in units of the weights' rms


class Keep(torch.autograd.Function):
    @staticmethod
    def forward(ctx, x, y):
        return y

    @staticmethod
    def backward(ctx, g):
        return g, None


def rnd(x):
    """round half up, like (v + 32768) >> 16"""
    return Keep.apply(x, torch.floor(x.detach() + 0.5))


class W4(nn.Module):
    """a matrix of 4-bit weights, -8 to 7, with a learned output scale"""

    def __init__(self, nout, nin, rms):
        super().__init__()
        self.w = nn.Parameter(torch.randn(nout, nin) / math.sqrt(nin))
        # x has size 32, weights 1 / STEP: choose m so that the output has size rms
        self.m = nn.Parameter(torch.tensor(math.log(65536 * rms / (32 / STEP * math.sqrt(nin)))))

    fixed = None                 # (weights, scale) once training is over

    def ints(self):
        if self.fixed:
            return self.fixed[0]
        s = STEP * self.w.detach().pow(2).mean().sqrt()
        return rnd(self.w / s).clamp(-8, 7)

    def scale(self):
        return self.fixed[1] if self.fixed else rnd(self.m.exp())

    def forward(self, x):
        return rnd(F.linear(x, self.ints().to(x.dtype)) * (self.scale() / 65536))


def norm(x, exact):
    r = x.pow(2).mean(-1, keepdim=True).add(1 / x.shape[-1]).sqrt()
    y = 32 * x / r
    if exact:
        # the program's square root and division round down
        m = torch.floor((32 << 16) / torch.floor(r.detach()).clamp(min=1))
        y = Keep.apply(y, x.detach() * (m / 65536))
    return rnd(y).clamp(-63, 63)


class Layer(nn.Module):
    def __init__(self, d, n):
        super().__init__()
        add = 256 * 2.0 / math.sqrt(n)
        self.q, self.k, self.v = W4(d, d, 24), W4(d, d, 3.0), W4(d, d, 3.0)
        self.o = W4(d, d, add)
        self.up, self.down = W4(4 * d, d, 24), W4(d, 4 * d, add)
        self.ms = nn.Parameter(torch.tensor(math.log(65536 * 32 / (24 * 3 * math.sqrt(HD)))))

    fixed = None                 # the score scale once training is over

    def forward(self, x, exact):
        B, N, D = x.shape
        h = norm(x, exact)
        cut = lambda y: y.view(B, N, D // HD, HD).transpose(1, 2)
        q = cut(self.q(h).clamp(-63, 63))
        k = cut(self.k(h).clamp(-8, 7))
        v = cut(self.v(h).clamp(-8, 7))
        ms = self.fixed if self.fixed is not None else rnd(self.ms.exp())
        if exact:
            y = q @ k.transpose(-1, -2)
            mask = torch.ones(N, N, dtype=torch.bool, device=x.device).triu(1)
            p = F.softmax((y * (ms / (65536 * 32))).masked_fill(mask, float("-inf")), -1)
            with torch.no_grad():
                y = y.masked_fill(mask, -1e9)
                i = torch.floor((y.amax(-1, keepdim=True) - y) * ms / 65536).clamp(max=255)
                e = torch.floor(4095 * torch.exp(-i / 32)).masked_fill(mask, 0)
                a = torch.floor(e * torch.floor((4095 << 20) / e.sum(-1, keepdim=True)) / (1 << 20))
            av = Keep.apply(p * 4095, a) @ v
        else:
            with torch.autocast("cuda", torch.bfloat16):
                av = F.scaled_dot_product_attention(
                    q * (ms / (65536 * 32)), k, v * 4095, is_causal=True, scale=1.0).float()
        z = rnd(av / 512).clamp(-63, 63)
        x = x + self.o(z.transpose(1, 2).reshape(B, N, D))
        h = self.up(norm(x, exact)).clamp(0, 63)
        return x + self.down(h)


class SROK(nn.Module):
    def __init__(self, d, l, v):
        super().__init__()
        self.d, self.l, self.v = d, l, v
        self.emb = W4(v, d, 1)
        self.pos = W4(T, d, 1)
        self.emb.m.requires_grad_(False)
        self.pos.m.requires_grad_(False)
        self.layers = nn.ModuleList(Layer(d, 2 * l) for _ in range(l))
        self.g = nn.Parameter(torch.tensor(math.log(1 / (96 * math.sqrt(d)))))

    def freeze(self):
        """Fix the whole numbers as export.py writes them and switch to double,
        where every sum is exact. After this the model is the program, word for word."""
        with torch.no_grad():
            for w in self.modules():
                if isinstance(w, W4):
                    w.fixed = (w.ints().double(), w.scale().double())
                if isinstance(w, Layer):
                    w.fixed = rnd(w.ms.exp()).double()
        return self.double()

    def forward(self, t, exact=True):
        """exact: all of the program's tables and rounding; slower.
        With double() weights the result is the program's, word for word."""
        e = self.emb.ints()
        x = (F.embedding(t, e) + self.pos.ints()[:t.shape[1]]) * 256
        x = x.to(self.g.dtype)
        for layer in self.layers:
            x = layer(x, exact)
        return F.linear(norm(x, exact), e.to(x.dtype)) * self.g.exp()
