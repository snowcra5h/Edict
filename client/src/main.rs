//! ask: put a prompt to SROK on a local copy of Solana and print what it writes.
//!
//! usage: ask [--model model/srok-1m] [--words 40] "Once upon a time"
//!        ask [--model model/srok-1m] --tokens < lines    (only prints token numbers)
//!
//! Needs build/NAME.so, made by `sh program/build.sh model/NAME.bin`.

use srok::chain::Chain;
use srok::pieces::Pieces;
use srok::{Shape, FEE, T};

fn main() {
    let (mut model, mut words, mut tokens, mut prompt) = ("model/srok-1m".to_string(), 40usize, false, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--model" => model = args.next().expect("--model NAME"),
            "--words" => words = args.next().and_then(|w| w.parse().ok()).expect("--words N"),
            "--tokens" => tokens = true,
            _ => prompt = Some(a),
        }
    }
    let pieces = Pieces::load(&format!("{model}.pieces"));
    if tokens {
        for line in std::io::stdin().lines() {
            let ids = pieces.encode(&line.unwrap().replace("\\n", "\n"));
            println!("{}", ids.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(" "));
        }
        return;
    }
    let Some(prompt) = prompt else {
        eprintln!("usage: ask [--model model/srok-1m] [--words 40] \"Once upon a time\"");
        std::process::exit(2);
    };
    let mut ids = vec![0u16];
    ids.extend(pieces.encode(&prompt));
    assert!(ids.len() < T, "the prompt is longer than {T} tokens");

    let name = model.rsplit('/').next().unwrap();
    let image = std::fs::read(format!("{model}.bin")).unwrap_or_else(|e| panic!("{model}.bin: {e}"));
    let so = std::fs::read(format!("build/{name}.so"))
        .unwrap_or_else(|_| panic!("build/{name}.so is missing: run `sh program/build.sh {model}.bin`"));
    let shape = Shape::of(&image);
    assert_eq!(pieces.len(), shape.v, "pieces and model do not belong together");

    let mut chain = Chain::new(&so, shape);
    let owner = chain.wallet();
    chain.upload(&owner, &image, None).expect("upload");
    let setup = chain.txs;

    let user = chain.wallet();
    let (txs, units) = (chain.txs, chain.units);
    let session = chain.open(&user, &ids).expect("open");
    chain.run(&user, &session, (ids.len() + words).min(T)).expect("run");
    let talk = chain.talk(&session);
    let (txs, units) = (chain.txs - txs, chain.units - units);
    chain.close(&user, &session).expect("close");

    let new = &talk.tokens[ids.len()..];
    let end = new.last() == Some(&0);
    println!("{}{}", pieces.clean(&prompt), pieces.decode(new));
    eprintln!();
    eprintln!("{} tokens in, {} out{}", ids.len(), new.len(), if end { ", the model ended the text" } else { "" });
    eprintln!("{txs} transactions, {:.1} million compute units, {:.6} SOL in base fees",
        units as f64 / 1e6, (txs * FEE) as f64 / 1e9);
    eprintln!("(local copy of Solana; the weights went up in {setup} transactions before that)");
}
