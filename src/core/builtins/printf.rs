//SPDX-FileCopyrightText: 2026 Ryuichi Ueda <ryuichiueda@gmail.com>
//SPDX-License-Identifier: BSD-3-Clause

mod token;

use crate::elements::substitution::Substitution;
use crate::error::exec::ExecError;
use crate::{Feeder, ShellCore, error, utils};
use token::PrintfToken;

fn scanner_normal(remaining: &str) -> usize {
    let mut pos = 0;

    for c in remaining.chars() {
        if c == '%' || c == '\\' {
            break;
        }
        pos += c.len_utf8();
    }
    pos
}

fn scanner_escaped_octet(remaining: &str) -> usize {
    let mut ans = 0;
    for (i, c) in remaining.chars().enumerate() {
        match (i, c) {
            (0, '\\') => {}
            (0, _) => break,
            (_, c) => {
                if !('0'..'8').contains(&c) {
                    break;
                }
            }
        }
        ans += 1;
    }

    if ans == 1 {
        return 0;
    }
    if ans > 4 {
        return 4;
    }
    ans
}

fn scanner_escaped_hex(remaining: &str) -> usize {
    let mut ans = 0;
    for (i, c) in remaining.chars().enumerate() {
        match (i, c) {
            (0, '\\') => {}
            (0, _) => break,
            (1, 'x') => {}
            (1, _) => break,
            (_, c) => {
                if ! c.is_ascii_digit()
                && !('a'..'g').contains(&c) 
                && !('A'..'G').contains(&c) {
                    break;
                }
            }
        }
        ans += 1;
    }

    if ans == 1 {
        return 0;
    }
    if ans > 4 {
        return 4;
    }
    ans
}


fn scanner_escaped_unicode(remaining: &str) -> usize {
    let mut ans = 0;
    let mut max_len = 6;
    for (i, c) in remaining.chars().enumerate() {
        match (i, c) {
            (0, '\\') => {}
            (0, _) => break,
            (1, 'U') => {max_len = 10;}
            (1, 'u') => {}
            (1, _) => break,
            (_, c) => {
                if ! c.is_ascii_digit()
                && !('a'..'g').contains(&c) 
                && !('A'..'G').contains(&c) {
                    break;
                }
            }
        }
        ans += 1;
    }

    if ans == 1 {
        return 0;
    }
    if ans > max_len {
        return max_len;
    }
    ans
}

fn scanner_escaped_char(remaining: &str) -> usize {
    if !remaining.starts_with("\\") {
        return 0;
    }

    match remaining.chars().nth(1) {
        Some(ch) => 1 + ch.len_utf8(),
        _ => 0,
    }
}

fn scanner_hash(remaining: &str) -> usize {
    let mut ans = 0;
    for c in remaining.chars() {
        if c != '#' {
            break;
        }
        ans += 1;
    }
    ans
}

fn scanner_format_num(remaining: &str) -> usize {
    let mut ans = 0;
    for c in remaining.chars() {
        if !"-.".contains(c) && !c.is_ascii_digit() {
            break;
        }

        ans += 1;
    }
    ans
}

pub fn parse(pattern: &str, b: bool, lc_numeric: &str) -> Vec<PrintfToken> {
    let mut remaining = pattern.to_string();
    let mut ans = vec![];
    let mut period = '.';
    if lc_numeric.contains("de_DE") {
        period = ',';
    }

    while !remaining.is_empty() {
        let len = scanner_normal(&remaining);
        if len > 0 {
            let tail = remaining.split_off(len);
            ans.push(PrintfToken::Normal(remaining));
            remaining = tail;
            continue;
        }

        let len = scanner_escaped_octet(&remaining);
        if len > 1 {
            let tail = remaining.split_off(len);
            let s = remaining[1..].to_string();
            ans.push(PrintfToken::EscapedOctet(s));
            remaining = tail;
            continue;
        }

        let len = scanner_escaped_hex(&remaining);
        if len > 2 {
            let tail = remaining.split_off(len);
            let s = remaining[2..].to_string();
            ans.push(PrintfToken::EscapedHex(s));
            remaining = tail;
            continue;
        }

        let len = scanner_escaped_unicode(&remaining);
        if len > 2 {
            let tail = remaining.split_off(len);
            let s = remaining[2..].to_string();
            ans.push(PrintfToken::EscapedUnicode(s));
            remaining = tail;
            continue;
        }

        let len = scanner_escaped_char(&remaining);
        if len > 0 {
            remaining.remove(0);
            let ch = remaining.remove(0);
            if ch != '%' {
                ans.push(PrintfToken::EscapedChar(ch));
            }else{ // % cannot be escaped
                ans.push(PrintfToken::Normal("\\".to_string()));
                remaining.insert(0, '%');
            }
            continue;
        }

        if remaining.starts_with("%") {
            remaining.remove(0); // %

            let mut has_hash = false;
            let mut num_part = String::new();
            let len = scanner_hash(&remaining);
            if len > 0 {
                let tail = remaining.split_off(len);
                has_hash = true;
                remaining = tail;
            }

            let len = scanner_format_num(&remaining);
            if len > 0 {
                let tail = remaining.split_off(len);
                num_part = remaining.clone();
                remaining = tail;
            }

            if b {
                let token = match remaining.chars().next() {
                    Some(c) => PrintfToken::Other("%".to_owned() + &num_part + &c.to_string()),
                    None => PrintfToken::Normal("%".to_string()),
                };

                remaining.remove(0);
                ans.push(token);
            }else{
                let token = match remaining.chars().next() {
                    Some('b') => PrintfToken::B(num_part),
                    Some('d') => PrintfToken::DI(num_part),
                    Some('i') => PrintfToken::DI(num_part),
                    Some('f') => PrintfToken::F(num_part, period),
                    Some('o') => PrintfToken::O(num_part, has_hash),
                    Some('s') => PrintfToken::S(num_part),
                    Some('u') => PrintfToken::U(num_part),
                    Some('x') => PrintfToken::X(num_part, has_hash),
                    Some('X') => PrintfToken::LargeX(num_part, has_hash),
                    Some('q') => PrintfToken::Q,
                    Some(c) => PrintfToken::Other("%".to_owned() + &num_part + &c.to_string()),
                    None => PrintfToken::Normal("%".to_string()),
                };
    
                remaining.remove(0);
                ans.push(token);
            }
        }
    }

    ans
}

fn format(pattern: &str, args: &mut Vec<String>, core: &mut ShellCore) -> Result<String, ExecError> {
    let mut ans = String::new();

    let mut tokens = parse(pattern, false, &get_lc_numeric(core));
    let mut fin = true;
//    let is_utf = get_lang(core).contains("UTF");

    for tok in tokens.iter_mut() {
        if tok.continue_() {
            fin = false;
        }
        ans += &tok.render_value(args, &get_lang(core))?;
    }

    if !args.is_empty()
        && !fin
        && let Ok(s) = format(pattern, args, core)
    {
        ans += &s;
    }
    Ok(ans)
}

fn arg_check(core: &mut ShellCore, args: &[String]) -> i32 {
    if args.len() < 2 || args[1] == "--help" || args[1] == "-v" && args.len() == 3 {
        let msg = "printf: usage: printf [-v var] format [arguments]".to_string();
        error::print(&msg, core);
        return 2;
    }

    if args[1] == "-v" && args.len() == 2 {
        let msg = "printf: -v: option requires an argument".to_string();
        error::print(&msg, core);
        let msg = "printf: usage: printf [-v var] format [arguments]".to_string();
        error::print(&msg, core);
        return 2;
    }

    0
}

fn get_lc_numeric(core: &mut ShellCore) -> String {
    if let Ok(lang) = core.db.get_param("LC_ALL") {
        if lang != "" {
            return lang;
        }
    }

    if let Ok(lang) = core.db.get_param("LC_NUMERIC") {
        if lang != "" {
            return lang;
        }
    }

    if let Ok(lang) = core.db.get_param("LANG") {
        if lang != "" {
            return lang;
        }
    }

    "en_US.UTF-8".to_string()
}

fn get_lang(core: &mut ShellCore) -> String {
    if let Ok(lang) = core.db.get_param("LC_ALL") {
        if lang != "" {
            return lang;
        }
    }

    if let Ok(lang) = core.db.get_param("LC_CTYPE") {
        if lang != "" {
            return lang;
        }
    }

    if let Ok(lang) = core.db.get_param("LANG") {
        if lang != "" {
            return lang;
        }
    }

    "en_US.UTF-8".to_string()
}

/*
fn utf_or_not(core: &mut ShellCore) -> bool {
    if let Ok(lang) = core.db.get_param("LC_ALL") {
        if lang != "" {
            return !lang.contains("ISO");
        }
    }

    if let Ok(lang) = core.db.get_param("LC_CTYPE") {
        if lang != "" {
            return !lang.contains("ISO");
        }
    }

    if let Ok(lang) = core.db.get_param("LANG") {
        if lang != "" {
            return !lang.contains("ISO");
        }
    }

    true
}
*/

fn printf_v(core: &mut ShellCore, args: &mut Vec<String>) -> i32 {
    if args[3] == "--" {
        args.remove(3);
    }


    let s = match format(&args[3], &mut args[4..].to_vec(), core) {
        Ok(ans) => ans,
        Err(e) => {
            let msg = String::from(&e);
            return super::error_(1, "printf", &msg, core);
        }
    };

    if args[2].contains("[") {
        let mut f = Feeder::new(&(args[2].clone() + "=" + &s));
        if let Ok(Some(mut a)) = Substitution::parse(&mut f, core, false, false) {
            if let Err(e) = a.eval(core, None, false) {
                let msg = String::from(&e);
                return super::error_(2, "printf", &msg, core);
            }
        } else {
            return 1;
        }
        return 0;
    }
    if let Err(e) = core.db.set_param(&args[2], &s, None) {
        let msg = String::from(&e);
        return super::error_(2, "printf", &msg, core);
    }

    0
}

pub fn printf(core: &mut ShellCore, args: &[String]) -> i32 {
    let mut args = args.to_owned();
    match arg_check(core, &args) {
        0 => {}
        n => return n,
    }

    if args[1] == "-v" {
        return printf_v(core, &mut args);
    }

    let s = match format(&args[1], &mut args[2..].to_vec(), core) {
        Ok(ans) => ans,
        Err(e) => {
            let msg = format!("printf: {e:?}");
            error::print(&msg, core);
            return 1;
        }
    };
    utils::string_binary::to_stdout(&s);
    0
}
