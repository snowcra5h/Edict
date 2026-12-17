//! Measures srok.so inside a local Solana runtime (LiteSVM).
//! usage: bench build/NAME.so build/NAME-naive.so width layers vocabulary
//!
//! The weights are random. This tells what a model costs, not what it writes.

use bench::{session, word, Chain, Plain, LIMIT, MAGIC, T};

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

fn model(size: usize, d: usize, l: usize, v: usize) -> Vec<u8> {
    let mut r = Rng(1);
    let mut m = vec![0u8; size];
    for c in m.chunks_mut(8) {
        c.copy_from_slice(&r.next().to_le_bytes());
    }
    for (i, x) in [MAGIC, d as u32, l as u32, v as u32].iter().enumerate() {
        m[i * 4..i * 4 + 4].copy_from_slice(&x.to_le_bytes());
    }
    let mut at = 16 + 56;
    for i in 0..256 {
        put(&mut m, at + i * 8, (4095.0 * (-(i as f64) / 32.0).exp()) as i64);
    }
    at += 256 * 8 + T * d / 2 + v * d / 2;
    let layer = 64 + 4 * d * d / 2 + 2 * 4 * d * d / 2;
    assert_eq!(at + l * layer, size, "layout");
    // scales that keep random activations in a normal range
    let one = 65536.0;
    let out = 32.0 * 4.6 * (d as f64).sqrt();
    let s = [32.0 / out, 3.5 / out, 3.5 / out, 400.0 / out, 32.0 / out, 200.0 / out, 64.0 / 630.0];
    for i in 0..l {
        for (j, x) in s.iter().enumerate() {
            put(&mut m, at + i * layer + j * 8, (x * one) as i64);
        }
    }
    m
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (d, l, v): (usize, usize, usize) = (a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
    let mut plain = Plain::new(&a[2]);
    let (msize, ssize) = plain.sizes();
    let params = v * d + T * d + l * 12 * d * d;

    let so = std::fs::read(&a[1]).unwrap();
    let mut r = Rng(2);
    let prompt: Vec<u16> = (0..PROMPT).map(|_| (r.next() % v as u64) as u16).collect();
    let m = model(msize, d, l, v);
    let mut c = Chain::new(&so, m.clone());
    c.put(c.session, session(ssize, &prompt));

    println!("width {d} layers {l} vocabulary {v}: {params} parameters");
    println!("  accounts: model {msize} bytes, session {ssize} bytes, program {} bytes", so.len());

    // 1. every step in its own transaction, compared with the plain version
    plain.start(&m, &session(ssize, &prompt));
    let (body, heads) = (1 + 3 * l, 8);
    let mut cost: Vec<(u32, u64)> = vec![];
    let mut per_pos = vec![0u64; T];
    for pos in 0..T {
        let steps = if pos + 1 < PROMPT { body } else { body + heads };
        for k in 0..steps {
            let cu = c.send(1, k as u32).unwrap_or_else(|e| panic!("pos {pos} step {k}: {e}"));
            plain.step(k as u32);
            cost.push((k as u32, cu));
            per_pos[pos] += cu;
        }
        assert!(c.data() == plain.data(), "pos {pos}: chain and plain version differ");
    }
    println!("  bit for bit equal to the plain version over {T} positions, {} transactions", cost.len());
    let at = |p: usize| per_pos[p] as f64 / 1e6;
    println!("  million units per token: {:.3} at position 11, {:.3} at 64, {:.3} at 128", at(10), at(63), at(127));
    let written: u64 = per_pos[PROMPT - 1..].iter().sum();
    let mean = written as f64 / (T - PROMPT + 1) as f64;
    println!("  mean {:.3} million, {:.2} units per parameter; biggest step {}", mean / 1e6, mean / params as f64,
        cost.iter().map(|c| c.1).max().unwrap());
    let last = &cost[cost.len() - body - heads..];
    let sum = |f: &dyn Fn(usize) -> bool| last.iter().filter(|c| f(c.0 as usize)).map(|c| c.1).sum::<u64>() / 1000;
    println!("  at 128, thousand units: attention {}, feed up {}, feed down {}, choosing the word {}",
        sum(&|k| k > 0 && k < body && (k - 1) % 3 == 0), sum(&|k| k > 0 && k < body && (k - 1) % 3 == 1),
        sum(&|k| k > 0 && k < body && (k - 1) % 3 == 2), sum(&|k| k >= body));
    let dump = c.data();
    let toks: Vec<u16> = (PROMPT..PROMPT + 12).map(|i| word(&dump, i)).collect();
    println!("  words written (numbers, weights are random): {toks:?}");

    // 2. a real answer, packed into as few transactions as fit
    c.put(c.session, session(ssize, &prompt));
    let total = (PROMPT - 1) * body + ANSWER * (body + heads);
    let (mut i, mut txs, mut cu) = (0, 0u64, 0u64);
    while i < total {
        let (mut n, mut sum) = (0, 0u64);
        while i + n < total && sum + cost[i + n].1 <= LIMIT - 20_000 {
            sum += cost[i + n].1;
            n += 1;
        }
        cu += c.send(n as u32, cost[i].0).unwrap_or_else(|e| panic!("packed, from step {i}: {e}"));
        txs += 1;
        i += n;
    }
    println!("  answer: {PROMPT} tokens in, {ANSWER} out: {txs} transactions, {:.1} million units, {:.6} SOL base fee",
        cu as f64 / 1e6, txs as f64 * 5000.0 / 1e9);
    println!("  = {:.2} transactions per token worked on", txs as f64 / (PROMPT - 1 + ANSWER) as f64);

    // 3. a wrong order is refused
    c.put(c.session, session(ssize, &prompt));
    c.send(2, 0).unwrap();
    assert!(c.send(1, 0).is_err() && c.send(1, 3).is_err() && c.send(1, 2).is_ok());
    println!("  a repeated or skipped step is refused");
}
