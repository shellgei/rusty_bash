//SPDX-FileCopyrightText: 2024 Ryuichi Ueda <ryuichiueda@gmail.com>
//SPDX-License-Identifier: BSD-3-Clause

mod comparator;
mod extglob;
mod parser;

#[derive(Debug)]
pub enum GlobElem {
    Normal(String),
    Symbol(char),
    OneOf(bool, Vec<MetaChar>),
    ExtGlob(char, Vec<String>),
}

#[derive(Debug)]
pub enum MetaChar {
    Normal(char),
    //BinChar(char),
    Range(char, char),
    CharClass(String),
    CollatingSymbol(String),
    EquivalenceClass(char),
}

pub fn parse_and_compare(word: &str, pattern: &str, extglob: bool, nocasematch: bool) -> bool {
    let pat = parser::parse(pattern, extglob, nocasematch);
    let mut word = word.to_string();

    if to_binary_mode(&pat) {
        word = make_bin_mode_string(&word);
    }

    match nocasematch {
        true  => compare(&word.to_lowercase(), &pat),
        false => compare(&word, &pat),
    }
}

pub fn make_bin_mode_string(word: &str) -> String {
    let mut bin_word = String::new();
    for ch in word.as_bytes() {
        if *ch as u32 >= 0x80 {
            bin_word.push(char::from_u32(0xE000 + (*ch as u32)).unwrap());
        }else{
            bin_word.push(*ch as char);
        }
    }

    bin_word
}

pub fn to_binary_mode(pat: &Vec<GlobElem>) -> bool {
    for p in pat.iter() {
        if let GlobElem::Normal(s) = p {
            for ch in s.chars() {
                if ch as u32 >= 0xE000 && ch as u32 <= 0xE0FF {
                    return true;
                }
            }
        }
    }
    false
}

pub fn compare(word: &str, pattern: &[GlobElem]) -> bool {
    comparator::shave_word(word, pattern)
        .iter()
        .any(|c| c.is_empty())
}

pub fn longest_match_length(word: &str, pattern: &[GlobElem]) -> usize {
    word.len()
        - comparator::shave_word(word, pattern)
            .iter()
            .map(|c| c.len())
            .min()
            .unwrap_or(word.len())
}

pub fn shortest_match_length(word: &str, pattern: &[GlobElem]) -> usize {
    word.len()
        - comparator::shave_word(word, pattern)
            .iter()
            .map(|c| c.len())
            .max()
            .unwrap_or(word.len())
}

pub fn parse(pattern: &str, extglob: bool, nocasematch: bool) -> Vec<GlobElem> {
    parser::parse(pattern, extglob, nocasematch)
}
