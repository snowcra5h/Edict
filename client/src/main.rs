//! ask: put a prompt to SROK on a local copy of Solana and print what it writes.
//!
//! usage: ask [--model model/srok-1m] [--words 40] "Once upon a time"
//!        ask --coin MINT [--holding AMOUNT] [--words 40] "Once upon a time"
//!        ask [--model model/srok-1m] --tokens < lines    (only prints token numbers)
//!
//! Needs build/NAME.so, made by `sh program/build.sh model/NAME.bin`.
//!
//! --coin asks the model that `deploy --coin MINT` sealed to a coin. The local
//! chain has no such coin, so `ask` makes a Token-2022 mint at MINT and, with
//! --holding, a token account of the asking wallet with that balance, both
//! through the Token-2022 program in the runtime. Without --holding the
//! wallet has no token account and OPEN is refused.

use srok::chain::{coin_of, model_of, Chain, TOKEN_2022};
use srok::pieces::Pieces;
use srok::{Shape, FEE, T};
use solana_account::Account;
use solana_address::Address;

/// Why OPEN refused a wallet, by the program's error number.
fn refusal(e: &str) -> &str {
    let code = e.split("Custom(").nth(1).and_then(|r| r.split(')').next()).unwrap_or("");
    match code {
        "40" => "the wallet has no token account for this coin",
        "41" => "that is not a token account",
        "42" => "the token account is for another coin",
        "43" => "the token account belongs to another wallet",
        "44" => "the wallet holds less than the minimum",
        _ => e,
    }
}

fn main() {
    let (mut model, mut words, mut tokens, mut prompt) = ("model/srok-1m".to_string(), 40usize, false, None);
    let (mut coin, mut holding) = (None, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--model" => model = args.next().expect("--model NAME"),
            "--words" => words = args.next().and_then(|w| w.parse().ok()).expect("--words N"),
            "--tokens" => tokens = true,
            "--coin" => coin = Some(args.next().and_then(|m| m.parse::<Address>().ok()).expect("--coin MINT")),
            "--holding" => holding = Some(args.next().and_then(|n| n.parse::<u64>().ok()).expect("--holding AMOUNT")),
            _ => prompt = Some(a),
        }
    }
    // a coin's model: which file it was made from, the program and the deployer
    let deployed = coin.map(|mint| {
        let note = std::fs::read_to_string(format!("build/coin-{mint}.txt"))
            .unwrap_or_else(|_| panic!("no model for this coin here: run `deploy --coin {mint} --min AMOUNT`"));
        let mut line = note.lines();
        model = line.next().unwrap().to_string();
        let mut address = || line.next().unwrap().parse::<Address>().unwrap();
        (mint, address(), address())
    });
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

    let (mut chain, mut token) = (Chain::new(&so, shape), None);
    let about;
    let user;
    if let Some((mint, program, deployer)) = deployed {
        // the chain as `deploy` left it: the program and the sealed model at their addresses
        chain = Chain::at(&so, shape, program);
        chain.model = model_of(&program, &deployer, &mint);
        let data = std::fs::read(format!("build/coin-{mint}.account")).unwrap();
        let (sealed, min) = coin_of(&data).expect("the saved model has no coin");
        assert!(sealed == mint && data.len() == shape.model_bytes(), "the saved model is for another coin or shape");
        let lamports = chain.svm.minimum_balance_for_rent_exemption(data.len());
        chain.svm.set_account(chain.model, Account { lamports, data, owner: program, executable: false, rent_epoch: u64::MAX }).unwrap();
        let issuer = chain.wallet();
        chain.mint(&issuer, &mint, &TOKEN_2022).expect("mint");
        user = chain.wallet();
        if let Some(amount) = holding {
            token = Some(chain.hold(&issuer, &mint, &user, amount).expect("token account"));
        }
        about = format!("model {} of coin {mint}, minimum {min}, the wallet holds {}", chain.model, holding.unwrap_or(0));
    } else {
        let owner = chain.wallet();
        chain.upload(&owner, &image, None).expect("upload");
        about = format!("the weights went up in {} transactions before that", chain.txs);
        user = chain.wallet();
    }
    let (txs, units) = (chain.txs, chain.units);
    let session = match chain.open_with(&user, &ids, token.as_ref()) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("refused: {}", refusal(&e));
            eprintln!("({about})");
            std::process::exit(1);
        }
    };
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
    eprintln!("(local copy of Solana; {about})");
}
