//! The plain version of the maths, run on the processor, to compare with the chain.
//!
//! It is program/srok.c built with -DNAIVE: the same steps, but every sum is
//! written as a simple loop instead of the packed arithmetic the chain uses.

use libloading::Library;

type Run = unsafe extern "C" fn(*const u8, *mut u8, u32, u32) -> u64;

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
        let path = std::fs::canonicalize(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        Plain { lib: unsafe { Library::new(path).unwrap() }, model: vec![], session: vec![] }
    }
    /// Start from a copy of the model account and the conversation account.
    pub fn start(&mut self, model: &[u8], session: &[u8]) {
        self.model = words(model);
        self.session = words(session);
    }
    pub fn step(&mut self, next: u32) {
        let run = unsafe { self.lib.get::<Run>(b"srok_run").unwrap() };
        let r = unsafe { run(self.model.as_ptr() as *const u8, self.session.as_mut_ptr() as *mut u8, 1, next) };
        assert_eq!(r, 0, "plain version, step {next}");
    }
    pub fn data(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.session.as_ptr() as *const u8, self.session.len() * 8) }
    }
}
