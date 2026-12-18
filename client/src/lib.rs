//! What the client and the tests share: word pieces, instructions, a local chain.

pub mod chain;
pub mod pieces;

/// How many tokens a conversation can hold.
pub const T: usize = 128;
/// The most compute units one Solana transaction may use.
pub const LIMIT: u64 = 1_400_000;
/// The base fee of one transaction with one signature, in lamports.
pub const FEE: u64 = 5000;
/// "SROK", the first four bytes of a model and of a conversation.
pub const MAGIC: u32 = 0x4B4F_5253;
/// Bytes of a model file before the weights start.
pub const HEADER: usize = 72;
/// Bytes a model account has after the weights: the coin's mint and the minimum balance.
pub const COIN: usize = 40;
/// The last steps of a word look at one eighth of the vocabulary each.
pub const HEADS: u32 = 8;

/// Width, layers and vocabulary, read from the first bytes of a model file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub d: usize,
    pub l: usize,
    pub v: usize,
}

impl Shape {
    pub fn of(model: &[u8]) -> Shape {
        let n = |i: usize| u32::from_le_bytes(model[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!(n(0) as u32, MAGIC, "not a SROK model");
        Shape { d: n(4), l: n(8), v: n(12) }
    }
    pub fn parameters(&self) -> usize {
        self.v * self.d + T * self.d + self.l * 12 * self.d * self.d
    }
    /// Size of a model file: header and weights.
    pub fn file_bytes(&self) -> usize {
        HEADER + 256 * 8 + T * self.d / 2 + self.v * self.d / 2 + self.l * (64 + 6 * self.d * self.d)
    }
    /// Size of a model account: the file, then the coin and its minimum.
    pub fn model_bytes(&self) -> usize {
        self.file_bytes() + COIN
    }
    pub fn session_bytes(&self) -> usize {
        24 + 32 + 2 * (T + 8) + 8 * (2 * self.d + 4 * self.d) + 16 + self.l * self.d * T + 32
    }
    /// Steps a word needs before the next one is chosen.
    pub fn body(&self) -> u32 {
        1 + 3 * self.l as u32
    }
}

/// The readable part of a conversation account.
#[derive(Clone, Debug, PartialEq)]
pub struct Talk {
    pub pos: u32,
    pub step: u32,
    pub nprompt: u32,
    pub done: bool,
    pub tokens: Vec<u16>,
}

impl Talk {
    pub fn of(data: &[u8]) -> Talk {
        let n = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
        let tokens = (0..n(16) as usize).map(|i| u16::from_le_bytes([data[56 + 2 * i], data[57 + 2 * i]])).collect();
        Talk { pos: n(4), step: n(8), nprompt: n(12), done: n(20) != 0, tokens }
    }
    /// Steps left until the conversation holds `target` tokens.
    pub fn steps_to(&self, shape: Shape, target: usize) -> u32 {
        let (body, mut steps, mut have) = (shape.body(), 0, self.tokens.len());
        let (mut pos, mut step) = (self.pos, self.step);
        while have < target {
            if pos + 1 < self.nprompt {
                steps += body - step;
            } else {
                steps += body + HEADS - step;
                have += 1;
            }
            pos += 1;
            step = 0;
        }
        steps
    }
}
