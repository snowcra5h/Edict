//! The program inside a local Solana runtime (LiteSVM), and its plain version.

use libloading::Library;
use litesvm::LiteSVM;
use solana_account::Account;
use solana_address::Address;
use solana_compute_budget_interface::ComputeBudgetInstruction;
use solana_instruction::{AccountMeta, Instruction};
use solana_keypair::Keypair;
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;

pub const T: usize = 128;
pub const LIMIT: u64 = 1_400_000;
pub const MAGIC: u32 = 0x4B4F_5253;

pub struct Chain {
    pub svm: LiteSVM,
    pub payer: Keypair,
    pub program: Address,
    pub model: Address,
    pub session: Address,
}

impl Chain {
    pub fn new(so: &[u8], model: Vec<u8>) -> Chain {
        let mut c = Chain {
            svm: LiteSVM::new().with_sigverify(false).with_transaction_history(0),
            payer: Keypair::new(),
            program: Address::new_unique(),
            model: Address::new_unique(),
            session: Address::new_unique(),
        };
        c.svm.add_program(c.program, so).expect("the runtime refused the program");
        c.svm.airdrop(&c.payer.pubkey(), 1_000_000_000_000).unwrap();
        c.put(c.model, model);
        c
    }
    pub fn send(&mut self, n: u32, expect: u32) -> Result<u64, String> {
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
    pub fn data(&self) -> Vec<u8> {
        self.svm.get_account(&self.session).unwrap().data
    }
    pub fn put(&mut self, at: Address, data: Vec<u8>) {
        let a = Account { lamports: 100_000_000_000, data, owner: self.program, executable: false, rent_epoch: u64::MAX };
        self.svm.set_account(at, a).unwrap();
    }
}

/// A fresh conversation that starts with these words.
pub fn session(size: usize, prompt: &[u16]) -> Vec<u8> {
    let mut s = vec![0u8; size];
    s[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    s[12..16].copy_from_slice(&(prompt.len() as u32).to_le_bytes());
    for (i, t) in prompt.iter().enumerate() {
        s[24 + 2 * i..26 + 2 * i].copy_from_slice(&t.to_le_bytes());
    }
    s
}

pub fn word(session: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([session[24 + 2 * i], session[25 + 2 * i]])
}

type Run = unsafe extern "C" fn(*const u8, *mut u8, u32, u32) -> u64;
type Size = unsafe extern "C" fn() -> u64;

/// The same maths written in the simplest way, run on the processor.
pub struct Plain {
    lib: Library,
    model: Vec<u64>,
    session: Vec<u64>,
}

fn words(b: &[u8]) -> Vec<u64> {
    b.chunks(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect()
}

impl Plain {
    pub fn new(path: &str) -> Plain {
        let lib = unsafe { Library::new(std::fs::canonicalize(path).unwrap()).unwrap() };
        Plain { lib, model: vec![], session: vec![] }
    }
    pub fn sizes(&self) -> (usize, usize) {
        let f = |n: &[u8]| unsafe { self.lib.get::<Size>(n).unwrap()() } as usize;
        (f(b"srok_model_size"), f(b"srok_session_size"))
    }
    pub fn start(&mut self, model: &[u8], session: &[u8]) {
        self.model = words(model);
        self.session = words(session);
    }
    pub fn step(&mut self, k: u32) {
        let run = unsafe { self.lib.get::<Run>(b"srok_run").unwrap() };
        let r = unsafe { run(self.model.as_ptr() as *const u8, self.session.as_mut_ptr() as *mut u8, 1, k) };
        assert_eq!(r, 0, "plain version, step {k}");
    }
    pub fn data(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.session.as_ptr() as *const u8, self.session.len() * 8) }
    }
}
