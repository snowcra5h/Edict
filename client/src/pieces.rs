//! Text to tokens and back: byte-pair encoding over a short list of word pieces.
//!
//! A pieces file has one line per token: `end`, `byte N` or `join A B`.
//! Token 0 marks the start and the end of a text.

use std::collections::HashMap;

pub struct Pieces {
    text: Vec<Vec<u8>>,
    byte: [Option<u16>; 256],
    join: HashMap<(u16, u16), u16>,
}

impl Pieces {
    pub fn load(path: &str) -> Pieces {
        let file = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let mut p = Pieces { text: vec![], byte: [None; 256], join: HashMap::new() };
        for (i, line) in file.lines().enumerate() {
            let w: Vec<&str> = line.split(' ').collect();
            let n = |k: usize| w[k].parse::<usize>().unwrap();
            let text = match w[0] {
                "end" => vec![],
                "byte" => {
                    p.byte[n(1)] = Some(i as u16);
                    vec![n(1) as u8]
                }
                "join" => {
                    p.join.insert((n(1) as u16, n(2) as u16), i as u16);
                    [p.text[n(1)].clone(), p.text[n(2)].clone()].concat()
                }
                other => panic!("{path}: line {}: {other}", i + 1),
            };
            p.text.push(text);
        }
        p
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Plain quotes and dashes, single spaces, and only characters the model knows.
    pub fn clean(&self, text: &str) -> String {
        let mut out = String::new();
        for c in text.chars() {
            match c {
                '\u{201c}' | '\u{201d}' => out.push('"'),
                '\u{2018}' | '\u{2019}' => out.push('\''),
                '\u{2014}' => out.push_str(" - "),
                '\u{2013}' => out.push('-'),
                '\u{2026}' => out.push_str("..."),
                '\t' | '\u{a0}' => out.push(' '),
                c if c.is_ascii() && self.byte[c as usize].is_some() => out.push(c),
                _ => {}
            }
        }
        let mut one = String::new();
        for c in out.chars() {
            if !(c == ' ' && one.ends_with(' ')) {
                one.push(c);
            }
        }
        one.trim().to_string()
    }

    /// The tokens of a text, without the start token.
    pub fn encode(&self, text: &str) -> Vec<u16> {
        let s = self.clean(text).into_bytes();
        let letter = |i: usize| i < s.len() && s[i].is_ascii_alphabetic();
        let (mut out, mut i) = (vec![], 0);
        while i < s.len() {
            // a word with the space before it, or one other character with its space
            let mut j = i + 1;
            if letter(i) || (s[i] == b' ' && letter(j)) {
                while letter(j) {
                    j += 1;
                }
            } else if s[i] == b' ' && j < s.len() {
                j += 1;
            }
            let mut w: Vec<u16> = s[i..j].iter().map(|&b| self.byte[b as usize].unwrap()).collect();
            // join the pair that was learned first, until no pair is known
            while let Some((k, id)) = (0..w.len().saturating_sub(1))
                .filter_map(|k| self.join.get(&(w[k], w[k + 1])).map(|&id| (k, id)))
                .min_by_key(|&(k, id)| (id, k))
            {
                w[k] = id;
                w.remove(k + 1);
            }
            out.extend(w);
            i = j;
        }
        out
    }

    pub fn decode(&self, tokens: &[u16]) -> String {
        let bytes: Vec<u8> = tokens.iter().flat_map(|&t| self.text[t as usize].clone()).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}
