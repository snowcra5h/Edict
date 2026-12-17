//! Lets the program write with trained weights, in the local Solana runtime.
//! usage: write NAME.so NAME-naive.so MODEL.bin layers words < prompts
//!
//! One prompt per line, as numbers. Prints one line each: the words, then the
//! number of transactions and compute units. Every byte of the conversation is
//! compared with the plain version after every word.

use bench::{session, word, Chain, Plain, LIMIT, T};
use std::io::BufRead;

const HEADS: usize = 8;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let body = 1 + 3 * a[4].parse::<usize>().unwrap();
    let max: usize = a[5].parse().unwrap();
    let mut plain = Plain::new(&a[2]);
    let model = std::fs::read(&a[3]).unwrap();
    let (msize, ssize) = plain.sizes();
    assert_eq!(model.len(), msize, "the model does not fit the program");
    let mut c = Chain::new(&std::fs::read(&a[1]).unwrap(), model.clone());

    for line in std::io::stdin().lock().lines() {
        let prompt: Vec<u16> = line.unwrap().split_whitespace().map(|x| x.parse().unwrap()).collect();
        let n = prompt.len();
        let start = session(ssize, &prompt);

        // step by step, against the plain version
        c.put(c.session, start.clone());
        plain.start(&model, &start);
        let mut cost = vec![];
        let mut end = n;
        for pos in 0..T {
            let steps = if pos + 1 < n { body } else { body + HEADS };
            for k in 0..steps {
                cost.push((k as u32, c.send(1, k as u32).unwrap()));
                plain.step(k as u32);
            }
            assert!(c.data() == plain.data(), "pos {pos}: chain and plain version differ");
            if pos + 1 >= n {
                end = pos + 2;
                if word(&c.data(), pos + 1) == 0 || end - n >= max {
                    break;
                }
            }
        }
        let first = c.data();

        // the same again in as few transactions as fit
        c.put(c.session, start);
        let (mut i, mut txs, mut cu) = (0, 0, 0);
        while i < cost.len() {
            let (mut k, mut sum) = (0, 0);
            while i + k < cost.len() && sum + cost[i + k].1 <= LIMIT - 20_000 {
                sum += cost[i + k].1;
                k += 1;
            }
            cu += c.send(k as u32, cost[i].0).unwrap();
            txs += 1;
            i += k;
        }
        assert!(c.data() == first, "packed and single steps differ");
        let out: Vec<String> = (n..end).map(|i| word(&first, i).to_string()).collect();
        println!("{} | {txs} | {cu}", out.join(" "));
    }
}
