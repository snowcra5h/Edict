//! Measures srok.so inside a local Solana runtime (LiteSVM).
//! usage: bench build/NAME.so build/NAME-naive.so width layers vocabulary
//!
//! The weights are random. This tells what a model costs, not what it writes.

use libloading::{Library, Symbol};
use litesvm::LiteSVM;
use solana_account::Account;
use solana_address::Address;
use solana_compute_budget_interface::ComputeBudgetInstruction;
use solana_instruction::{AccountMeta, Instruction};
use solana_keypair::Keypair;
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;

const T: usize = 128;
const LIMIT: u64 = 1_400_000;
const PROMPT: usize = 10;
const ANSWER: usize = 40;

type Run = unsafe extern "C" fn(*const u8, *mut u8, u32, u32) -> u64;
type Size = unsafe extern "C" fn() -> u64;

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
    for (i, x) in [0x4B4F_5253u32, d as u32, l as u32, v as u32].iter().enumerate() {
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

struct Chain {
    svm: LiteSVM,
    payer: Keypair,
    program: Address,
    model: Address,
    session: Address,
}

impl Chain {
    fn send(&mut self, n: u32, expect: u32) -> Result<u64, String> {
        let mut data = n.to_le_bytes().to_vec();
        data.extend(expect.to_le_bytes());
        let ix = [
            ComputeBudgetInstruction::set_compute_unit_limit(LIMIT as u32),
            Instruction {
                program_id: self.program,
                accounts: vec![
                    AccountMeta::new_readonly(self.model, false),
                    AccountMeta::new(self.session, false),
                ],
                data,
            },
        ];
        let mut msg = Message::new(&ix, Some(&self.payer.pubkey()));
        msg.recent_blockhash = self.svm.latest_blockhash();
        let tx = Transaction::new_unsigned(msg);
        match self.svm.send_transaction(tx) {
            Ok(m) => Ok(m.compute_units_consumed),
            Err(e) => Err(format!("{:?} after {} units", e.err, e.meta.compute_units_consumed)),
        }
    }
    fn data(&self) -> Vec<u8> {
        self.svm.get_account(&self.session).unwrap().data
    }
    fn put(&mut self, at: Address, data: Vec<u8>) {
        let a = Account { lamports: 100_000_000_000, data, owner: self.program, executable: false, rent_epoch: u64::MAX };
        self.svm.set_account(at, a).unwrap();
    }
}

fn session(size: usize, v: usize) -> Vec<u8> {
    let mut s = vec![0u8; size];
    let mut r = Rng(2);
    s[0..4].copy_from_slice(&0x4B4F_5253u32.to_le_bytes());
    s[12..16].copy_from_slice(&(PROMPT as u32).to_le_bytes());
    for i in 0..PROMPT {
        let t = (r.next() % v as u64) as u16;
        s[24 + 2 * i..26 + 2 * i].copy_from_slice(&t.to_le_bytes());
    }
    s
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (d, l, v): (usize, usize, usize) = (a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
    let lib = unsafe { Library::new(std::fs::canonicalize(&a[2]).unwrap()).unwrap() };
    let naive: Symbol<Run> = unsafe { lib.get(b"srok_run").unwrap() };
    let msize = unsafe { lib.get::<Size>(b"srok_model_size").unwrap()() } as usize;
    let ssize = unsafe { lib.get::<Size>(b"srok_session_size").unwrap()() } as usize;
    let params = v * d + T * d + l * 12 * d * d;

    let so = std::fs::read(&a[1]).unwrap();
    let mut c = Chain {
        svm: LiteSVM::new().with_sigverify(false).with_transaction_history(0),
        payer: Keypair::new(),
        program: Address::new_unique(),
        model: Address::new_unique(),
        session: Address::new_unique(),
    };
    c.svm.add_program(c.program, &so).expect("the runtime refused the program");
    c.svm.airdrop(&c.payer.pubkey(), 1_000_000_000_000).unwrap();
    let m = model(msize, d, l, v);
    c.put(c.model, m.clone());
    c.put(c.session, session(ssize, v));

    println!("width {d} layers {l} vocabulary {v}: {params} parameters");
    println!("  accounts: model {msize} bytes, session {ssize} bytes, program {} bytes", so.len());

    // 1. every step in its own transaction, compared with the plain version
    let m64: Vec<u64> = m.chunks(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
    let s0 = session(ssize, v);
    let mut s64: Vec<u64> = s0.chunks(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
    let (body, heads) = (1 + 3 * l, 8);
    let mut cost: Vec<(u32, u64)> = vec![];
    let mut per_pos = vec![0u64; T];
    for pos in 0..T {
        let steps = if pos + 1 < PROMPT { body } else { body + heads };
        for k in 0..steps {
            let cu = c.send(1, k as u32).unwrap_or_else(|e| panic!("pos {pos} step {k}: {e}"));
            let r = unsafe { naive(m64.as_ptr() as *const u8, s64.as_mut_ptr() as *mut u8, 1, k as u32) };
            assert_eq!(r, 0);
            cost.push((k as u32, cu));
            per_pos[pos] += cu;
        }
        let plain = unsafe { std::slice::from_raw_parts(s64.as_ptr() as *const u8, ssize) };
        assert!(c.data() == plain, "pos {pos}: chain and plain version differ");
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
    let toks: Vec<u16> = (PROMPT..PROMPT + 12).map(|i| u16::from_le_bytes([dump[24 + 2 * i], dump[25 + 2 * i]])).collect();
    println!("  words written (numbers, weights are random): {toks:?}");

    // 2. a real answer, packed into as few transactions as fit
    c.put(c.session, session(ssize, v));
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
    c.put(c.session, session(ssize, v));
    c.send(2, 0).unwrap();
    assert!(c.send(1, 0).is_err() && c.send(1, 3).is_err() && c.send(1, 2).is_ok());
    println!("  a repeated or skipped step is refused");
}
