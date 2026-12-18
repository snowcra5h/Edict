//! deploy: upload a model, seal it to a coin, and keep the result for `ask --coin`.
//!
//! usage: deploy [--model model/srok-1m] --coin MINT --min AMOUNT
//!
//! Runs on a local copy of Solana. The model account goes to the address
//! derived from the deployer and the mint, and SEAL stores MINT and AMOUNT in
//! it. AMOUNT is in the token's smallest unit: with 6 decimals, one token is
//! 1000000. The sealed account is saved to build/coin-MINT.account and its
//! addresses to build/coin-MINT.txt, because the local chain ends with the process.
//!
//! Needs build/NAME.so, made by `sh program/build.sh model/NAME.bin`.

use srok::chain::Chain;
use srok::{Shape, FEE};
use solana_address::Address;

fn main() {
    let (mut model, mut coin, mut min) = ("model/srok-1m".to_string(), None, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--model" => model = args.next().expect("--model NAME"),
            "--coin" => coin = args.next().and_then(|m| m.parse::<Address>().ok()),
            "--min" => min = args.next().and_then(|n| n.parse::<u64>().ok()).filter(|n| *n > 0),
            _ => coin = None,
        }
    }
    let (Some(coin), Some(min)) = (coin, min) else {
        eprintln!("usage: deploy [--model model/srok-1m] --coin MINT --min AMOUNT");
        eprintln!("MINT is the coin's mint address, AMOUNT at least 1, in the token's smallest unit");
        std::process::exit(2);
    };
    let name = model.rsplit('/').next().unwrap();
    let image = std::fs::read(format!("{model}.bin")).unwrap_or_else(|e| panic!("{model}.bin: {e}"));
    let so = std::fs::read(format!("build/{name}.so"))
        .unwrap_or_else(|_| panic!("build/{name}.so is missing: run `sh program/build.sh {model}.bin`"));

    let mut chain = Chain::new(&so, Shape::of(&image));
    let owner = chain.wallet();
    chain.upload(&owner, &image, Some((coin, min))).expect("upload");
    let account = chain.bytes(&chain.model);
    std::fs::write(format!("build/coin-{coin}.account"), &account).unwrap();
    std::fs::write(format!("build/coin-{coin}.txt"), format!("{model}\n{}\n{owner}\n", chain.program)).unwrap();

    println!("model    {}", chain.model);
    println!("coin     {coin}");
    println!("minimum  {min}");
    eprintln!();
    eprintln!("{} bytes in {} transactions, {:.6} SOL in base fees", account.len(), chain.txs, (chain.txs * FEE) as f64 / 1e9);
    eprintln!("(local copy of Solana; program {}, deployer {owner})", chain.program);
    eprintln!("the model address is the system program's address with seed:");
    eprintln!("deployer, the first 32 characters of the mint, the program");
}
