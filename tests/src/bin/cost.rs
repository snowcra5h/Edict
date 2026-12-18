//! cost: measures what a model of a given size costs, with random weights.
//!
//! usage: cost NAME width layers vocabulary   (needs build/NAME.so and build/NAME-plain.so)
//!
//! Random weights say what a model costs, not what it writes. Every byte of the
//! conversation is compared with the plain version after every position.

use srok::chain::Chain;
use srok::{Shape, HEADER, HEADS, MAGIC, T};
use srok_tests::Plain;
use solana_account::Account;

const PROMPT: usize = 10;
const ANSWER: usize = 40;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
}

fn put(m: &mut [u8], at: usize, v: i64) {
    m[at..at + 8].copy_from_slice(&v.to_le_bytes());
}

/// A sealed model with random weights and scales that keep the numbers in a normal range.
fn model(s: Shape) -> Vec<u8> {
    let (d, l, v) = (s.d, s.l, s.v);
    let mut r = Rng(1);
    let mut m = vec![0u8; s.model_bytes()];
    for c in m[HEADER..s.file_bytes()].chunks_mut(8) {
        c.copy_from_slice(&r.next().to_le_bytes());
    }
    for (i, x) in [MAGIC, d as u32, l as u32, v as u32, 1].iter().enumerate() {
        m[i * 4..i * 4 + 4].copy_from_slice(&x.to_le_bytes());
    }
    let mut at = HEADER;
    for i in 0..256 {
        put(&mut m, at + i * 8, (4095.0 * (-(i as f64) / 32.0).exp()) as i64);
    }
    at += 256 * 8 + T * d / 2 + v * d / 2;
    let layer = 64 + 6 * d * d;
    let out = 32.0 * 4.6 * (d as f64).sqrt();
    let scales = [32.0 / out, 3.5 / out, 3.5 / out, 400.0 / out, 32.0 / out, 200.0 / out, 64.0 / 630.0];
    for i in 0..l {
        for (j, x) in scales.iter().enumerate() {
            put(&mut m, at + i * layer + j * 8, (x * 65536.0) as i64);
        }
    }
    m
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize| a[i].parse::<usize>().unwrap();
    let shape = Shape { d: n(2), l: n(3), v: n(4) };
    let so = std::fs::read(format!("build/{}.so", a[1])).unwrap();
    let mut plain = Plain::new(&format!("build/{}-plain.so", a[1]));
    let mut c = Chain::new(&so, shape);
    let user = c.wallet();
    // placed directly: uploading random numbers would only cost time
    let acct = Account { lamports: 1 << 40, data: model(shape), owner: c.program, executable: false, rent_epoch: u64::MAX };
    c.svm.set_account(c.model, acct).unwrap();
    let mut r = Rng(2);
    let prompt: Vec<u16> = (0..PROMPT).map(|_| (r.next() % shape.v as u64) as u16).collect();

    println!("width {} layers {} vocabulary {}: {} parameters", shape.d, shape.l, shape.v, shape.parameters());
    println!("  accounts: model {} bytes, conversation {} bytes, program {} bytes",
        shape.model_bytes(), shape.session_bytes(), so.len());

    // 1. every step in its own transaction
    let s = c.open(&user, &prompt).unwrap();
    plain.start(&c.bytes(&c.model), &c.bytes(&s));
    let body = shape.body();
    let mut per_pos = vec![0u64; T];
    let (mut last, mut big, mut count) = ([0u64; 4], 0, 0);
    for pos in PROMPT - 1..T - 1 {
        for p in if pos == PROMPT - 1 { 0 } else { pos }..=pos {
            let steps = if p + 1 < PROMPT { body } else { body + HEADS };
            for k in 0..steps {
                let cu = c.send(&user, &c.run_ix(&s, 1, k)).unwrap_or_else(|e| panic!("pos {p} step {k}: {e}"));
                plain.step(k);
                per_pos[p] += cu;
                big = big.max(cu);
                count += 1;
                if pos == T - 2 {
                    last[if k == 0 { 3 } else if k >= body { 3 } else { ((k - 1) % 3) as usize }] += cu;
                }
            }
            assert!(c.bytes(&s) == plain.data(), "pos {p}: chain and plain version differ");
        }
    }
    println!("  bit for bit equal to the plain version over {} positions, {count} transactions", T - 1);
    let at = |p: usize| per_pos[p] as f64 / 1e6;
    println!("  million units per token: {:.3} at position 11, {:.3} at 64, {:.3} at 127", at(10), at(63), at(T - 2));
    let mean = per_pos[PROMPT - 1..T - 1].iter().sum::<u64>() as f64 / (T - PROMPT) as f64;
    println!("  mean {:.3} million, {:.2} units per parameter; biggest step {big}",
        mean / 1e6, mean / shape.parameters() as f64);
    println!("  at 127, thousand units: attention {}, feed up {}, feed down {}, the rest {}",
        last[0] / 1000, last[1] / 1000, last[2] / 1000, last[3] / 1000);

    // 2. a whole answer the way the client sends it
    let (txs, units) = (c.txs, c.units);
    let s = c.open(&user, &prompt).unwrap();
    c.run(&user, &s, PROMPT + ANSWER).unwrap();
    c.close(&user, &s).unwrap();
    let (txs, units) = (c.txs - txs, c.units - units);
    println!("  answer: {PROMPT} tokens in, {ANSWER} out: {txs} transactions, {:.1} million units, {:.6} SOL base fee",
        units as f64 / 1e6, (txs * srok::FEE) as f64 / 1e9);
}
