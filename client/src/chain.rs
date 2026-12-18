//! A Solana runtime inside this process (LiteSVM), and the instructions SROK takes.
//!
//! Everything goes through transactions, as it would on a network: the accounts
//! are created by the system program, the weights are uploaded in pieces and
//! sealed, a conversation is opened, run and closed. Two things differ from a
//! network: the program is placed directly (no deploy), and signatures are not
//! checked, so an address is enough to stand for a wallet.

use crate::{Shape, Talk, FEE, HEADER, LIMIT};
use litesvm::LiteSVM;
use solana_address::Address;
use solana_compute_budget_interface::ComputeBudgetInstruction;
use solana_instruction::{AccountMeta, Instruction};
use solana_message::Message;
use solana_transaction::Transaction;

/// Bytes of weights in one upload transaction.
const CHUNK: usize = 960;

pub struct Chain {
    pub svm: LiteSVM,
    pub program: Address,
    pub model: Address,
    pub shape: Shape,
    /// Transactions sent and compute units used so far, failed ones included.
    pub txs: u64,
    pub units: u64,
}

fn data(what: u64, rest: &[u8]) -> Vec<u8> {
    let mut d = what.to_le_bytes().to_vec();
    d.extend(rest);
    d.resize(d.len().div_ceil(8) * 8, 0);
    d
}

impl Chain {
    /// A fresh chain with the program on it and an empty model account.
    pub fn new(so: &[u8], shape: Shape) -> Chain {
        let mut svm = LiteSVM::new().with_sigverify(false).with_transaction_history(0);
        let program = Address::new_unique();
        svm.add_program(program, so).expect("the runtime refused the program");
        Chain { svm, program, model: Address::new_unique(), shape, txs: 0, units: 0 }
    }

    /// A new wallet with some SOL in it.
    pub fn wallet(&mut self) -> Address {
        let a = Address::new_unique();
        self.svm.airdrop(&a, 1_000_000_000_000).unwrap();
        a
    }

    pub fn balance(&self, a: &Address) -> u64 {
        self.svm.get_account(a).map(|a| a.lamports).unwrap_or(0)
    }

    pub fn bytes(&self, a: &Address) -> Vec<u8> {
        self.svm.get_account(a).map(|a| a.data).unwrap_or_default()
    }

    pub fn talk(&self, session: &Address) -> Talk {
        Talk::of(&self.bytes(session))
    }

    fn tx(&self, payer: &Address, ixs: &[Instruction]) -> Transaction {
        let mut msg = Message::new(ixs, Some(payer));
        msg.recent_blockhash = self.svm.latest_blockhash();
        Transaction::new_unsigned(msg)
    }

    /// Sends one transaction. Returns the compute units it used.
    pub fn send(&mut self, payer: &Address, ixs: &[Instruction]) -> Result<u64, String> {
        self.txs += 1;
        match self.svm.send_transaction(self.tx(payer, ixs)) {
            Ok(m) => {
                self.units += m.compute_units_consumed;
                Ok(m.compute_units_consumed)
            }
            Err(e) => {
                self.units += e.meta.compute_units_consumed;
                Err(format!("{:?}", e.err))
            }
        }
    }

    /// Runs a transaction without keeping its effects.
    pub fn simulate(&self, payer: &Address, ixs: &[Instruction]) -> Result<u64, String> {
        match self.svm.simulate_transaction(self.tx(payer, ixs)) {
            Ok(s) => Ok(s.meta.compute_units_consumed),
            Err(e) => Err(format!("{:?}", e.err)),
        }
    }

    /// The system program's "create account": space, deposit, and who owns it.
    pub fn create(&self, payer: &Address, new: &Address, space: usize) -> Instruction {
        let mut d = 0u32.to_le_bytes().to_vec();
        d.extend(self.svm.minimum_balance_for_rent_exemption(space).to_le_bytes());
        d.extend((space as u64).to_le_bytes());
        d.extend(self.program.to_bytes());
        Instruction {
            program_id: Address::default(),
            accounts: vec![AccountMeta::new(*payer, true), AccountMeta::new(*new, true)],
            data: d,
        }
    }

    fn ix(&self, a: AccountMeta, b: AccountMeta, data: Vec<u8>) -> Instruction {
        Instruction { program_id: self.program, accounts: vec![a, b], data }
    }

    pub fn run_ix(&self, session: &Address, steps: u32, next: u32) -> Vec<Instruction> {
        let arg = [steps.to_le_bytes(), next.to_le_bytes()].concat();
        vec![
            ComputeBudgetInstruction::set_compute_unit_limit(LIMIT as u32),
            self.ix(AccountMeta::new_readonly(self.model, false), AccountMeta::new(*session, false), data(0, &arg)),
        ]
    }

    pub fn write_ix(&self, owner: &Address, offset: usize, bytes: &[u8]) -> Instruction {
        let arg = [&(offset as u64).to_le_bytes()[..], bytes].concat();
        self.ix(AccountMeta::new(self.model, false), AccountMeta::new_readonly(*owner, true), data(1, &arg))
    }

    pub fn seal_ix(&self, owner: &Address) -> Instruction {
        self.ix(AccountMeta::new(self.model, false), AccountMeta::new_readonly(*owner, true), data(2, &[]))
    }

    pub fn open_ix(&self, session: &Address, user: &Address, prompt: &[u16]) -> Instruction {
        let mut arg = (prompt.len() as u64).to_le_bytes().to_vec();
        arg.extend(prompt.iter().flat_map(|t| t.to_le_bytes()));
        let mut ix = self.ix(AccountMeta::new(*session, false), AccountMeta::new_readonly(*user, true), data(3, &arg));
        ix.accounts.push(AccountMeta::new_readonly(self.model, false));
        ix
    }

    pub fn close_ix(&self, session: &Address, user: &Address) -> Instruction {
        self.ix(AccountMeta::new(*session, false), AccountMeta::new(*user, true), data(4, &[]))
    }

    /// Creates the model account, uploads the weights and seals them.
    pub fn upload(&mut self, owner: &Address, model: &[u8]) -> Result<(), String> {
        assert_eq!(model.len(), self.shape.model_bytes(), "model file size");
        let body = &model[HEADER..];
        for (i, chunk) in body.chunks(CHUNK).enumerate() {
            let mut ixs = vec![];
            if i == 0 {
                ixs.push(self.create(owner, &self.model, model.len()));
            }
            ixs.push(self.write_ix(owner, HEADER + i * CHUNK, chunk));
            self.send(owner, &ixs)?;
        }
        self.send(owner, &[self.seal_ix(owner)]).map(|_| ())
    }

    /// Creates a conversation account and opens it with a prompt.
    pub fn open(&mut self, user: &Address, prompt: &[u16]) -> Result<Address, String> {
        let s = Address::new_unique();
        let ixs = [self.create(user, &s, self.shape.session_bytes()), self.open_ix(&s, user, prompt)];
        self.send(user, &ixs).map(|_| s)
    }

    /// Runs until the conversation holds `target` tokens or the text ends.
    /// Packs as many steps into a transaction as fit, found by simulating.
    pub fn run(&mut self, payer: &Address, session: &Address, target: usize) -> Result<(), String> {
        let mut n = 1;
        loop {
            let t = self.talk(session);
            if t.done || t.tokens.len() >= target {
                return Ok(());
            }
            let left = t.steps_to(self.shape, target);
            n = n.min(left);
            let mut shrunk = false;
            loop {
                match self.simulate(payer, &self.run_ix(session, n, t.step)) {
                    // the model may end the text before the steps are used up
                    Err(e) if n == 1 => return Err(e),
                    Err(_) => {
                        n -= 1;
                        shrunk = true;
                    }
                    Ok(u) if !shrunk && n < left && u + u / n as u64 + 60_000 < LIMIT => n += 1,
                    Ok(_) => break,
                }
            }
            self.send(payer, &self.run_ix(session, n, t.step))?;
        }
    }

    pub fn close(&mut self, user: &Address, session: &Address) -> Result<(), String> {
        self.send(user, &[self.close_ix(session, user)]).map(|_| ())
    }

    /// Base fees of everything sent so far, in lamports.
    pub fn fees(&self) -> u64 {
        self.txs * FEE
    }
}
