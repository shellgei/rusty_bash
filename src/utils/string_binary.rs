//SPDX-FileCopyrightText: 2025 Ryuichi Ueda <ryuichiueda@gmail.com>
//SPDX-License-Identifier: BSD-3-Clause

use std::ffi::CString;
use std::io::{Write, stdout};

pub fn to_carg(arg: &str) -> CString {
    let mut tmp = String::new();
    let mut unicode8num = 0;
    let mut bin = vec![];

    for c in arg.chars() {
        if c as u32 >= 0xE080 && c as u32 <= 0xE0FF {
            //a char in [0x80, 0xFF] is shifted to an
            let num: u8 = (c as u32 - 0xE000) as u8; // unused UTF-8 region.
            let ch = unsafe { String::from_utf8_unchecked(vec![num]) };
            tmp.push_str(&ch);
        } else if c as u32 >= 0xF000 && c as u32 <= 0xF0FF {
            let num: u8 = (c as u32 - 0xF000) as u8; // unused UTF-8 region.
            bin.push(num); 
        } else if c as u32 >= 0xE200 && c as u32 <= 0xE4FF {
            unicode8num <<= 8;
            unicode8num += c as u32 & 0xFF;
        } else if c as u32 >= 0xE100 && c as u32 <= 0xE1FF {
            unicode8num <<= 8;
            unicode8num += c as u32 & 0xFF;
            let ch = unsafe { char::from_u32_unchecked(unicode8num) }.to_string();
            unicode8num = 0; //　^ An error occurs on debug mode.
            tmp.push_str(&ch);
        } else if c != '\0' {
            //Null chars are omitted since any command cannot handle args containing
            tmp.push(c); //them. 
        }
    }

    if bin.is_empty() {
        CString::new(tmp.to_string()).unwrap()
    } else {
        //TODO: ここでUTF8に変換

        bin = old_unicode_to_utf8bin(&mut bin);
        CString::new(bin).unwrap()
    }
}

fn old_unicode_to_utf8bin(u8s: &mut Vec<u8>) -> Vec<u8> {
    let mut num = 0;

    while ! u8s.is_empty() && u8s[0] == 0 {
        u8s.remove(0);
    }

    let len = u8s.len();
    for (i, e) in u8s.into_iter().enumerate() {
        num += (*e as u64) << ((len-i-1)*8);
    }

    let mut ans = vec![];
    for i in 0..6 {
        let b = ((num >> (6*(5-i))) & 63) + 128;
        ans.push( b as u8 );
    }
    ans[0] += 124;

    ans
}

pub fn old_unicode_to_string(num: u64) -> String {
    let mut ans = String::new();
    let mut start = false;
    for i in 0..8 {
        let n = (( num >> (8*(7-i)) ) & 0xFF) as u32;
        if n > 0 {
            start = true;
        }

        if start {
            ans.push_str(&char::from_u32(n + 0xF000).unwrap().to_string());
        }
    }

    ans
}

pub fn to_stdout(arg: &str) {
    let mut unicode8num = 0;

    for c in arg.chars() {
        if c as u32 >= 0xE080 && c as u32 <= 0xE0FF {
            //a char in [0x80, 0xFF] is shifted to an
            let num: u8 = (c as u32 - 0xE000) as u8; // unused UTF-8 region.
            let ch = unsafe { String::from_utf8_unchecked(vec![num]) };
            print!("{}", ch);
        } else if c as u32 >= 0xE200 && c as u32 <= 0xE4FF {
            unicode8num <<= 8;
            unicode8num += c as u32 & 0xFF;
        } else if c as u32 >= 0xE100 && c as u32 <= 0xE1FF {
            unicode8num <<= 8;
            unicode8num += c as u32 & 0xFF;
            let ch = unsafe { char::from_u32_unchecked(unicode8num) }.to_string();
            unicode8num = 0; //　^ An error occurs on debug mode.
            print!("{}", ch);
        } else {
            print!("{}", c);
        }
    }
    stdout().flush().unwrap()
}

pub fn format_error_msg(s: &str) -> String {
    let mut ans = String::new();
    let mut quote = false;

    for ch in s.chars() {
        if ch as u32 >= 0xE000 && ch as u32 <= 0xE0FF {
            let bin = (ch as u32) - 0xE000;
            ans += &format!("\\{:o}", bin);
            quote = true;
        }else{
            ans.push(ch);
        }
    }

    match quote {
        true  => format!("$'{}'", ans),
        false => ans,
    }
}

pub fn to_cargs(args: &[String]) -> Vec<CString> {
    args.iter().map(|s| to_carg(s)).collect()
}
