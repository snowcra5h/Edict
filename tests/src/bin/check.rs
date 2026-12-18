//! check: tries to break the program with one trained model. Stops at the first failure.
//!
//! usage: check model/NAME     (needs build/NAME.so and build/NAME-plain.so)

use srok::chain::{coin_of, model_of, Chain, TOKEN, TOKEN_2022};
use srok::pieces::Pieces;
use srok::{Shape, COIN, HEADER, T};
use srok_tests::Plain;
use solana_account::Account;
use solana_address::Address;

const WORDS: usize = 40;

/// The transaction must fail with this error number from the program.
fn refused(r: Result<u64, String>, code: u32, what: &str) {
    match r {
        Ok(_) => panic!("not refused: {what}"),
        Err(e) => assert!(e.contains(&format!("Custom({code})")), "{what}: expected error {code}, got {e}"),
    }
}

fn ok(what: &str) {
    println!("ok    {what}");
}

/// Runs one step per transaction and compares every byte with the plain version.
fn single(c: &mut Chain, plain: &mut Plain, payer: &Address, s: &Address, target: usize) -> u64 {
    plain.start(&c.bytes(&c.model), &c.bytes(s));
    let mut steps = 0;
    loop {
        let t = c.talk(s);
        if t.done || t.tokens.len() >= target {
            return steps;
        }
        c.send(payer, &c.run_ix(s, 1, t.step)).unwrap();
        plain.step(t.step);
        assert!(c.bytes(s) == plain.data(), "chain and plain version differ at step {steps}");
        steps += 1;
    }
}

fn main() {
    let model = std::env::args().nth(1).expect("usage: check model/NAME");
    let name = model.rsplit('/').next().unwrap();
    let image = std::fs::read(format!("{model}.bin")).unwrap();
    let so = std::fs::read(format!("build/{name}.so")).unwrap();
    let mut plain = Plain::new(&format!("build/{name}-plain.so"));
    let pieces = Pieces::load(&format!("{model}.pieces"));
    let shape = Shape::of(&image);
    println!("{name}: {} parameters", shape.parameters());

    // word pieces: the lines of tests/pieces.txt are "text | tokens of the 1,024 list | of the 2,048 list"
    let mut prompts = vec![];
    for line in std::fs::read_to_string("tests/pieces.txt").unwrap().lines() {
        let col: Vec<&str> = line.split(" | ").collect();
        let want: Vec<u16> = col[if shape.v == 1024 { 1 } else { 2 }].split(' ').map(|x| x.parse().unwrap()).collect();
        let text = col[0].replace("\\n", "\n");
        assert_eq!(pieces.encode(&text), want, "{text}");
        assert_eq!(pieces.decode(&want), pieces.clean(&text));
        prompts.push([vec![0], want].concat());
    }
    ok("text to tokens and back gives the expected numbers");

    // ---- the weights -------------------------------------------------
    let mut c = Chain::new(&so, shape);
    let (owner, stranger, ann, ben) = (c.wallet(), c.wallet(), c.wallet(), c.wallet());
    let first = [c.create(&owner, &c.model, shape.model_bytes()), c.write_ix(&owner, HEADER, &image[HEADER..HEADER + 960])];
    c.send(&owner, &first).unwrap();
    refused(c.send(&stranger, &[c.write_ix(&stranger, HEADER, &[1; 8])]), 20, "a stranger wrote weights");
    refused(c.send(&stranger, &[c.seal_ix(&stranger, None)]), 20, "a stranger sealed the model");
    refused(c.send(&owner, &[c.write_ix(&owner, 0, &[1; 8])]), 22, "write into the header");
    refused(c.send(&owner, &[c.write_ix(&owner, image.len() - 8, &[1; 16])]), 22, "write past the weights");
    refused(c.send(&owner, &[c.write_ix(&owner, image.len(), &[1; 8])]), 22, "write into the coin");
    refused(c.open(&ann, &prompts[0]).map(|_| 0), 3, "opened on weights that are not sealed");
    refused(c.send(&owner, &[c.seal_ix(&owner, Some((Address::default(), 1)))]), 23, "sealed to an empty mint");
    refused(c.send(&owner, &[c.seal_ix(&owner, Some((Address::new_unique(), 0)))]), 23, "sealed with a minimum of zero");
    ok("only the owner can write weights, and nothing runs before they are sealed");

    let mut c = Chain::new(&so, shape);
    let (owner, stranger, ann, ben) = (owner, stranger, ann, ben);
    for w in [owner, stranger, ann, ben] {
        c.svm.airdrop(&w, 1_000_000_000_000).unwrap();
    }
    c.upload(&owner, &image, None).unwrap();
    let up = c.txs;
    let on = c.bytes(&c.model);
    assert!(on[HEADER..image.len()] == image[HEADER..] && on[16] == 1 && on[24..56] == owner.to_bytes());
    assert!(on.len() == image.len() + COIN && on[image.len()..] == [0; COIN]);
    refused(c.send(&owner, &[c.write_ix(&owner, HEADER, &[1; 8])]), 21, "write after the seal");
    assert!(c.bytes(&c.model) == on);
    ok(&format!("the account holds the file's weights after {up} transactions, and a sealed model cannot change"));

    let real = c.model;
    let s = c.open(&ann, &prompts[0]).unwrap();
    c.model = Address::new_unique();
    let fake = Account { lamports: 1 << 40, data: on.clone(), owner: Address::new_unique(), executable: false, rent_epoch: u64::MAX };
    c.svm.set_account(c.model, fake).unwrap();
    refused(c.send(&ann, &c.run_ix(&s, 1, 0)), 13, "ran on weights from another program");
    c.model = Address::new_unique();
    let copy = Account { lamports: 1 << 40, data: on.clone(), owner: c.program, executable: false, rent_epoch: u64::MAX };
    c.svm.set_account(c.model, copy).unwrap();
    refused(c.send(&ann, &c.run_ix(&s, 1, 0)), 6, "ran on another model than the one it was opened for");
    c.model = real;
    ok("weights in an account of another program are refused, and a conversation runs only on its own model");

    // ---- the answers ---------------------------------------------------
    let (mut steps, mut txs, mut finals) = (0, 0, vec![]);
    for p in &prompts {
        let target = (p.len() + WORDS).min(T);
        let a = c.open(&ann, p).unwrap();
        steps += single(&mut c, &mut plain, &ann, &a, target);
        let b = c.open(&ann, p).unwrap();
        let before = c.txs;
        c.run(&ann, &b, target).unwrap();
        txs += c.txs - before;
        assert!(c.bytes(&a) == c.bytes(&b), "packed and single steps differ");
        finals.push(c.bytes(&a));
    }
    ok(&format!("{} answers: every byte equals the plain version after each of {steps} steps", prompts.len()));
    ok(&format!("the same answers packed into {txs} transactions come out identical"));

    // what PyTorch wrote with the same weights, saved by train/expected.py
    let torch = std::fs::read_to_string(format!("tests/answers-{name}.txt")).unwrap();
    for ((p, f), line) in prompts.iter().zip(&finals).zip(torch.lines()) {
        let want: Vec<u16> = line.split(" ").map(|x| x.parse().unwrap()).collect();
        assert_eq!(srok::Talk::of(f).tokens[p.len()..], want[..], "the chain and PyTorch wrote different words");
    }
    ok("the answers are word for word what PyTorch wrote in training");

    // ---- order, and stopping halfway -------------------------------------
    let s = c.open(&ann, &prompts[0]).unwrap();
    c.send(&ann, &c.run_ix(&s, 3, 0)).unwrap();
    let mid = c.bytes(&s);
    refused(c.send(&ann, &c.run_ix(&s, 1, 0)), 4, "a step ran twice");
    refused(c.send(&ann, &c.run_ix(&s, 1, 2)), 4, "a step ran twice");
    refused(c.send(&ann, &c.run_ix(&s, 1, 4)), 4, "a step was skipped");
    assert!(c.bytes(&s) == mid);
    ok("a repeated or skipped step is refused and changes nothing");

    let e = c.send(&ann, &c.run_ix(&s, 100_000, 3)).expect_err("more work than fits should fail");
    assert!(e.contains("ProgramFailedToComplete"), "{e}");
    assert!(c.bytes(&s) == mid);
    c.run(&ann, &s, (prompts[0].len() + WORDS).min(T)).unwrap();
    assert!(c.bytes(&s) == finals[0]);
    ok("a transaction that runs out of compute changes nothing, and the answer still comes out the same");

    // ---- two people at once ----------------------------------------------
    let (pa, pb) = (&prompts[0], &prompts[1]);
    let (a, b) = (c.open(&ann, pa).unwrap(), c.open(&ben, pb).unwrap());
    loop {
        let (ta, tb) = (c.talk(&a), c.talk(&b));
        let (da, db) = (ta.done || ta.tokens.len() >= pa.len() + WORDS, tb.done || tb.tokens.len() >= pb.len() + WORDS);
        if da && db {
            break;
        }
        if !da {
            c.send(&ben, &c.run_ix(&a, 1, ta.step)).unwrap(); // Ben pays for a step of Ann's
        }
        if !db {
            c.send(&ben, &c.run_ix(&b, 2.min(tb.steps_to(shape, pb.len() + WORDS)), tb.step)).unwrap();
        }
    }
    assert!(c.bytes(&a) == finals[0], "Ann's answer changed");
    assert!(c.talk(&b).tokens == srok::Talk::of(&finals[1]).tokens, "Ben's answer changed");
    refused(c.send(&ben, &[c.open_ix(&a, &ben, pb, None)]), 30, "Ben reopened Ann's conversation");
    refused(c.send(&ben, &[c.close_ix(&a, &ben)]), 30, "Ben closed Ann's conversation");
    assert!(c.bytes(&a) == finals[0]);
    ok("two conversations mixed step by step give the same answers, and neither user can touch the other's");

    // ---- prompts the program must refuse ---------------------------------
    for (p, code) in [(vec![], 31), (vec![0; T], 31), (vec![0, shape.v as u16], 32)] {
        refused(c.send(&ann, &[c.open_ix(&a, &ann, &p, None)]), code, "a bad prompt was accepted");
    }
    assert!(c.bytes(&a) == finals[0]);
    ok("an empty prompt, a too long one and an unknown token are refused");

    // ---- the end, reuse, and the deposit ---------------------------------
    c.run(&ann, &a, T).unwrap();
    let t = c.talk(&a);
    assert!(t.done && (t.tokens.len() == T || t.tokens.last() == Some(&0)));
    refused(c.send(&ann, &c.run_ix(&a, 1, t.step)), 5, "ran past the end");
    ok(&format!("a conversation stops for good at {} tokens", t.tokens.len()));

    c.send(&ann, &[c.open_ix(&a, &ann, pa, None)]).unwrap();
    c.run(&ann, &a, pa.len() + WORDS).unwrap();
    assert!(c.talk(&a).tokens == srok::Talk::of(&finals[0]).tokens);
    ok("the user can ask again in the same account and gets the same answer");

    let (deposit, before) = (c.balance(&a), c.balance(&ann));
    c.close(&ann, &a).unwrap();
    assert!(c.bytes(&a).is_empty() && c.balance(&a) == 0);
    let back = c.balance(&ann) - before;
    assert!(back + 10_000 >= deposit && back <= deposit, "deposit {deposit}, got back {back}");
    ok("closing removes the account and gives the whole deposit back");

    // ---- a model that belongs to a coin -----------------------------------
    // The mints and token accounts are made by the Token-2022 and SPL Token
    // programs that LiteSVM ships. MIN is 1,000 tokens at 6 decimals.
    const MIN: u64 = 1_000_000_000;
    let (coin, other, classic) = (Address::new_unique(), Address::new_unique(), Address::new_unique());
    c.mint(&owner, &coin, &TOKEN_2022).unwrap();
    c.mint(&owner, &other, &TOKEN_2022).unwrap();
    c.mint(&owner, &classic, &TOKEN).unwrap();
    let plain_model = c.model;
    c.upload(&owner, &image, Some((coin, MIN))).unwrap();
    let coin_model = c.model;
    let on = c.bytes(&coin_model);
    assert!(coin_model == model_of(&c.program, &owner, &coin) && coin_model != plain_model);
    assert!(coin_of(&on) == Some((coin, MIN)) && on[HEADER..image.len()] == image[HEADER..]);
    assert!(coin_of(&c.bytes(&plain_model)).is_none());
    refused(c.send(&owner, &[c.seal_ix(&owner, Some((other, 1)))]), 21, "sealed again with another coin");
    refused(c.upload(&owner, &image, Some((coin, 1))).map(|_| 0), 0, "a second model for the same deployer and coin");
    ok("a model sealed with a coin sits at the address derived from deployer and mint, and keeps mint and minimum");

    let p = &prompts[0];
    let held = c.hold(&owner, &coin, &ann, MIN).unwrap();
    let account = c.bytes(&held);
    assert!(account.len() == 170 && account[165] == 2 && account[166..] == [7, 0, 0, 0]);
    let s = c.open_with(&ann, p, Some(&held)).unwrap();
    c.run(&ann, &s, p.len() + WORDS).unwrap();
    assert!(c.talk(&s).tokens == srok::Talk::of(&finals[0]).tokens);
    ok("a holder with exactly the minimum opens a conversation and gets the same answer");

    refused(c.open(&ben, p).map(|_| 0), 40, "opened without a token account");
    let empty = c.hold(&owner, &coin, &ben, 0).unwrap();
    refused(c.open_with(&ben, p, Some(&empty)).map(|_| 0), 44, "opened with an empty token account");
    ok("a wallet without the coin is refused");

    let low = c.hold(&owner, &coin, &ben, MIN - 1).unwrap();
    refused(c.open_with(&ben, p, Some(&low)).map(|_| 0), 44, "opened with one unit less than the minimum");
    ok("a balance below the minimum is refused");

    let wrong = c.hold(&owner, &other, &ben, 10 * MIN).unwrap();
    refused(c.open_with(&ben, p, Some(&wrong)).map(|_| 0), 42, "opened with a token account of another coin");
    ok("a token account of another coin is refused");

    refused(c.open_with(&ben, p, Some(&held)).map(|_| 0), 43, "Ben opened with Ann's token account");
    ok("someone else's token account is refused");

    // what is not a token account: the mint, a wallet, and a copy of Ann's
    // token account with Ben as owner that no token program holds
    refused(c.open_with(&ben, p, Some(&coin)).map(|_| 0), 41, "the mint was taken as a token account");
    refused(c.open_with(&ben, p, Some(&ann)).map(|_| 0), 41, "a wallet was taken as a token account");
    let mut forged = account.clone();
    forged[32..64].copy_from_slice(&ben.to_bytes());
    let fake = Address::new_unique();
    let acct = Account { lamports: 1 << 30, data: forged, owner: c.program, executable: false, rent_epoch: u64::MAX };
    c.svm.set_account(fake, acct).unwrap();
    refused(c.open_with(&ben, p, Some(&fake)).map(|_| 0), 41, "a forged token account was accepted");
    ok("an account that no token program owns is refused, whatever its bytes say");

    // the balance is read at OPEN: after a burn Ann cannot open again,
    // and the conversation she has open still runs to its end
    let burn = solana_instruction::Instruction {
        program_id: TOKEN_2022,
        accounts: vec![
            solana_instruction::AccountMeta::new(held, false),
            solana_instruction::AccountMeta::new(coin, false),
            solana_instruction::AccountMeta::new_readonly(ann, true),
        ],
        data: [&[8u8][..], &1u64.to_le_bytes()].concat(),
    };
    c.send(&ann, &[burn]).unwrap();
    refused(c.send(&ann, &[c.open_ix(&s, &ann, p, Some(&held))]), 44, "reopened after the balance fell");
    refused(c.open_with(&ann, p, Some(&held)).map(|_| 0), 44, "opened after the balance fell");
    c.run(&ann, &s, p.len() + WORDS + 4).unwrap();
    assert!(c.talk(&s).tokens.len() == p.len() + WORDS + 4 || c.talk(&s).done);
    ok("the balance is checked at OPEN: below the minimum nothing new opens, an open conversation runs on");

    // a second coin, on the SPL Token program, has its own model
    c.upload(&owner, &image, Some((classic, 1))).unwrap();
    assert!(c.model == model_of(&c.program, &owner, &classic) && c.model != coin_model);
    let old = c.hold(&owner, &classic, &ben, 1).unwrap();
    assert!(c.bytes(&old).len() == 165);
    let b = c.open_with(&ben, p, Some(&old)).unwrap();
    refused(c.open_with(&ben, p, Some(&wrong)).map(|_| 0), 42, "the other coin opened this model");
    c.model = coin_model;
    refused(c.send(&ben, &c.run_ix(&b, 1, 0)), 6, "a conversation ran on the model of another coin");
    refused(c.open_with(&ben, p, Some(&old)).map(|_| 0), 42, "a holder of one coin opened the model of another");
    ok("each coin has its own model; SPL Token and Token-2022 accounts both pass, each only for its coin");
    println!("all checks passed");
}
