//! A Solana runtime inside this process (LiteSVM), and the instructions SROK takes.
//!
//! Everything goes through transactions, as it would on a network: the accounts
//! are created by the system program, the weights are uploaded in pieces and
//! sealed, a conversation is opened, run and closed. Two things differ from a
//! network: the program is placed directly (no deploy), and signatures are not
//! checked, so an address is enough to stand for a wallet.
//!
//! A model can belong to a coin. Its account then sits at an address derived
//! from the deployer and the mint, and OPEN takes the caller's token account.
//! The runtime ships the SPL Token and Token-2022 programs; `mint` and `hold`
//! use them to make a mint and a token account for the tests and for `ask`.

use crate::{Shape, Talk, FEE, HEADER, LIMIT};
use litesvm::LiteSVM;
use solana_address::Address;
use solana_compute_budget_interface::ComputeBudgetInstruction;
use solana_instruction::{AccountMeta, Instruction};
use solana_message::Message;
use solana_transaction::Transaction;

/// Bytes of weights in one upload transaction.
const CHUNK: usize = 960;

/// The two programs a coin's token accounts can belong to.
pub const TOKEN: Address = Address::from_str_const("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA");
pub const TOKEN_2022: Address = Address::from_str_const("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb");

/// The seed of a coin's model account: the first 32 characters of the mint address.
pub fn seed(mint: &Address) -> String {
    mint.to_string().chars().take(32).collect()
}

/// Where the model of a coin sits: the system program's address with seed,
/// from the deployer, the seed of the mint, and the program.
pub fn model_of(program: &Address, deployer: &Address, mint: &Address) -> Address {
    Address::create_with_seed(deployer, &seed(mint), program).expect("address with seed")
}

/// What a sealed model account says about its coin: the mint and the least balance.
pub fn coin_of(account: &[u8]) -> Option<(Address, u64)> {
    let at = account.len().checked_sub(crate::COIN)?;
    let mint: [u8; 32] = account[at..at + 32].try_into().unwrap();
    let min = u64::from_le_bytes(account[at + 32..].try_into().unwrap());
    (mint != [0; 32]).then(|| (Address::from(mint), min))
}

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
        Chain::at(so, shape, Address::new_unique())
    }

    /// The same, with the program at a given address.
    pub fn at(so: &[u8], shape: Shape, program: Address) -> Chain {
        let mut svm = LiteSVM::new().with_sigverify(false).with_transaction_history(0);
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
        self.create_for(payer, new, space, &self.program)
    }

    fn create_for(&self, payer: &Address, new: &Address, space: usize, owner: &Address) -> Instruction {
        let mut d = 0u32.to_le_bytes().to_vec();
        d.extend(self.svm.minimum_balance_for_rent_exemption(space).to_le_bytes());
        d.extend((space as u64).to_le_bytes());
        d.extend(owner.to_bytes());
        Instruction {
            program_id: Address::default(),
            accounts: vec![AccountMeta::new(*payer, true), AccountMeta::new(*new, true)],
            data: d,
        }
    }

    /// The system program's "create account with seed", for the model of a coin.
    /// The payer is the base of the address, so no second signature is needed.
    pub fn create_seeded(&self, payer: &Address, mint: &Address, space: usize) -> Instruction {
        let seed = seed(mint);
        let mut d = 3u32.to_le_bytes().to_vec();
        d.extend(payer.to_bytes());
        d.extend((seed.len() as u64).to_le_bytes());
        d.extend(seed.as_bytes());
        d.extend(self.svm.minimum_balance_for_rent_exemption(space).to_le_bytes());
        d.extend((space as u64).to_le_bytes());
        d.extend(self.program.to_bytes());
        Instruction {
            program_id: Address::default(),
            accounts: vec![AccountMeta::new(*payer, true), AccountMeta::new(model_of(&self.program, payer, mint), false)],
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

    /// Seals the weights. With a coin, the model keeps its mint and the least
    /// balance (in the token's smallest unit) that may open a conversation.
    pub fn seal_ix(&self, owner: &Address, coin: Option<(Address, u64)>) -> Instruction {
        let arg = coin.map(|(mint, min)| [&mint.to_bytes()[..], &min.to_le_bytes()].concat()).unwrap_or_default();
        self.ix(AccountMeta::new(self.model, false), AccountMeta::new_readonly(*owner, true), data(2, &arg))
    }

    /// `token` is the user's token account, needed when the model has a coin.
    pub fn open_ix(&self, session: &Address, user: &Address, prompt: &[u16], token: Option<&Address>) -> Instruction {
        let mut arg = (prompt.len() as u64).to_le_bytes().to_vec();
        arg.extend(prompt.iter().flat_map(|t| t.to_le_bytes()));
        let mut ix = self.ix(AccountMeta::new(*session, false), AccountMeta::new_readonly(*user, true), data(3, &arg));
        ix.accounts.push(AccountMeta::new_readonly(self.model, false));
        ix.accounts.extend(token.map(|t| AccountMeta::new_readonly(*t, false)));
        ix
    }

    pub fn close_ix(&self, session: &Address, user: &Address) -> Instruction {
        self.ix(AccountMeta::new(*session, false), AccountMeta::new(*user, true), data(4, &[]))
    }

    /// Creates the model account, uploads the weights and seals them.
    /// With a coin, the account goes to the address derived from owner and mint.
    pub fn upload(&mut self, owner: &Address, model: &[u8], coin: Option<(Address, u64)>) -> Result<(), String> {
        assert_eq!(model.len(), self.shape.file_bytes(), "model file size");
        if let Some((mint, _)) = coin {
            self.model = model_of(&self.program, owner, &mint);
        }
        let body = &model[HEADER..];
        for (i, chunk) in body.chunks(CHUNK).enumerate() {
            let mut ixs = vec![];
            if i == 0 {
                ixs.push(match coin {
                    Some((mint, _)) => self.create_seeded(owner, &mint, self.shape.model_bytes()),
                    None => self.create(owner, &self.model, self.shape.model_bytes()),
                });
            }
            ixs.push(self.write_ix(owner, HEADER + i * CHUNK, chunk));
            self.send(owner, &ixs)?;
        }
        self.send(owner, &[self.seal_ix(owner, coin)]).map(|_| ())
    }

    /// Creates a conversation account and opens it with a prompt.
    pub fn open(&mut self, user: &Address, prompt: &[u16]) -> Result<Address, String> {
        self.open_with(user, prompt, None)
    }

    /// The same for the model of a coin: `token` is the user's token account.
    pub fn open_with(&mut self, user: &Address, prompt: &[u16], token: Option<&Address>) -> Result<Address, String> {
        let s = Address::new_unique();
        let ixs = [self.create(user, &s, self.shape.session_bytes()), self.open_ix(&s, user, prompt, token)];
        self.send(user, &ixs).map(|_| s)
    }

    /// Makes a mint with 6 decimals at `mint`, run by `token_program`. Local
    /// runtime only: the mint address does not sign. `authority` may mint.
    pub fn mint(&mut self, authority: &Address, mint: &Address, token_program: &Address) -> Result<(), String> {
        let init = [&[20u8, 6][..], &authority.to_bytes(), &[0]].concat(); // InitializeMint2, no freeze authority
        let ixs = [
            self.create_for(authority, mint, 82, token_program),
            Instruction { program_id: *token_program, accounts: vec![AccountMeta::new(*mint, false)], data: init },
        ];
        self.send(authority, &ixs).map(|_| ())
    }

    /// Makes a token account of `owner` for `mint` and mints `amount` into it.
    /// A Token-2022 account gets the immutable owner extension, as the
    /// associated token accounts of pump.fun coins have: 170 bytes.
    pub fn hold(&mut self, authority: &Address, mint: &Address, owner: &Address, amount: u64) -> Result<Address, String> {
        let program = self.svm.get_account(mint).ok_or("no such mint")?.owner;
        let (account, ext) = (Address::new_unique(), program == TOKEN_2022);
        let one = |data: Vec<u8>, accounts| Instruction { program_id: program, accounts, data };
        let mut ixs = vec![self.create_for(authority, &account, if ext { 170 } else { 165 }, &program)];
        if ext {
            ixs.push(one(vec![22], vec![AccountMeta::new(account, false)])); // InitializeImmutableOwner
        }
        let init = [&[18u8][..], &owner.to_bytes()].concat(); // InitializeAccount3
        ixs.push(one(init, vec![AccountMeta::new(account, false), AccountMeta::new_readonly(*mint, false)]));
        if amount > 0 {
            let to = [&[7u8][..], &amount.to_le_bytes()].concat(); // MintTo
            let accounts = vec![AccountMeta::new(*mint, false), AccountMeta::new(account, false), AccountMeta::new_readonly(*authority, true)];
            ixs.push(one(to, accounts));
        }
        self.send(authority, &ixs).map(|_| account)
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
