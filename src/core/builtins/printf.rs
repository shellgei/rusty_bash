//SPDX-FileCopyrightText: 2024 Ryuichi Ueda <ryuichiueda@gmail.com>
//SPDX-License-Identifier: BSD-3-Clause

use crate::elements::substitution::Substitution;
use crate::error::arith::ArithError;
use crate::error::exec::ExecError;
use crate::{Feeder, ShellCore, error, utils};

#[derive(Debug, Clone)]
enum PrintfToken {
    B(String),
    DI(String),
    F(String),
    O(String, bool),
    S(String),
    U(String),
    X(String, bool),
    LargeX(String, bool),
    Q,
    Other(String),
    Normal(String),
    EscapedOctet(String),
    EscapedHex(String),
    EscapedUnicode(String),
    EscapedChar(char),
}

impl PrintfToken {
    fn continue_(&self) -> bool {
        !matches!(self, Self::Normal(_) | Self::EscapedChar(_))
    }

    fn to_int(s: &String) -> Result<isize, ExecError> {
        if s.starts_with("'") && s.len() > 1 {
            let ch = match s.chars().nth(1) {
                Some(n) => n,
                None => return Err(ExecError::Other("Invalid char: ".to_owned() + s)),
            };
            return Ok(ch as isize);
        }

        match s.parse::<isize>() {
            Ok(n) => Ok(n),
            Err(_) => Err(ArithError::InvalidNumber(s.to_string()).into()),
        }
    }

    fn to_float(s: &String) -> Result<f64, ExecError> {
        match s.parse::<f64>() {
            Ok(n) => Ok(n),
            Err(_) => Err(ArithError::InvalidNumber(s.to_string()).into()),
        }
    }

    fn padding_float(s: &mut String, fmt: String) {
        if fmt.is_empty() {
            return;
        }

        let mut widths = fmt.split('.').collect::<Vec<&str>>().to_vec();
        let mut nums = s.split('.').collect::<Vec<&str>>();
        while widths.len() < 2 {
            widths.push("0");
        }
        while nums.len() < 2 {
            nums.push("");
        }

        let mut int_part = nums[0].to_string();
        let int_wid = widths[0].to_string();
        Self::padding(&mut int_part, int_wid, true);

        let mut frac_part = nums[1].to_string();
        let frac_wid = widths[1].to_string().parse::<usize>().unwrap_or(0);

        while frac_part.len() > frac_wid {
            frac_part.pop();
        }
        while frac_part.len() < frac_wid {
            frac_part.push('0');
        }


        *s = int_part + "." + &frac_part;
    }

    fn padding(s: &mut String, fmt: String, is_int: bool) {
        if fmt.is_empty() {
            return;
        }

        let mut right = false;
        let mut padding = ' ';
        let mut fmt = fmt;

        if fmt.starts_with("-") {
            fmt.remove(0);
            right = true;
        }
        if fmt.starts_with("0") {
            padding = fmt.remove(0);
        }

        if !is_int {
            padding = ' ';
        }

        let len = fmt.parse::<usize>().unwrap_or(0);
        if right {
            while s.len() < len {
                s.push(' ');
            }
            return;
        }

        if is_int && s.starts_with("-") && padding == '0' {
            while s.len() < len {
                s.insert(1, '0');
            }
            return;
        }

        while s.len() < len {
            s.insert(0, padding);
        }
    }

    fn render_value(&mut self, args: &mut Vec<String>, is_utf: bool) -> Result<String, ExecError> {
        match self {
            Self::DI(fmt) => {
                let mut a = pop(args);
                Self::padding(&mut a, fmt.clone(), true);
                Ok(a)
            }
            Self::U(fmt) => {
                let mut a = pop(args);
                if a.starts_with("-") {
                    a.remove(0);
                    let mut num = a.parse::<u64>()?;
                    num = u64::MAX - num + 1;
                    let mut a = num.to_string();
                    Self::padding(&mut a, fmt.clone(), true);
                    Ok(a)
                } else {
                    Self::padding(&mut a, fmt.clone(), true);
                    Ok(a)
                }
            }
            Self::F(fmt) => {
                let mut a = format!("{:.6}", Self::to_float(&pop(args))?);
                Self::padding_float(&mut a, fmt.clone());
                Ok(a)
            }
            Self::S(fmt) => {
                let mut a = pop(args);
                Self::padding(&mut a, fmt.clone(), false);
                Ok(a)
            }
            Self::B(fmt) => {
                let mut parsed = String::new();
                let mut tokens = parse(&pop(args), true);
                for tok in tokens.iter_mut() {
                    parsed += &tok.render_value(args, is_utf)?;
                }
                let mut a = replace_escape(&parsed);
                Self::padding(&mut a, fmt.clone(), false);
                Ok(a)
            }
            Self::X(fmt, hash) => {
                let mut a = format!("{:x}", Self::to_int(&pop(args))?);
                if *hash {
                    a = "0x".to_owned() + &a;
                }

                Self::padding(&mut a, fmt.clone(), true);
                Ok(a)
            }
            Self::O(fmt, hash) => {
                let mut a = format!("{:o}", Self::to_int(&pop(args))?);
                if *hash {
                    a.insert(0, '0');
                }

                Self::padding(&mut a, fmt.clone(), true);
                Ok(a)
            }
            Self::LargeX(fmt, hash) => {
                let mut a = format!("{:X}", Self::to_int(&pop(args))?);
                if *hash {
                    a = "0X".to_owned() + &a;
                }

                Self::padding(&mut a, fmt.clone(), true);
                Ok(a)
            }
            Self::Q => {
                let a = pop(args);
                let mut q = a
                    .replace("\\", "\\\\")
                    .replace("$", "\\$")
                    .replace("|", "\\|")
                    .replace("\"", "\\\"")
                    .replace("'", "\\\'")
                    .replace("~", "\\~")
                    .replace("(", "\\(")
                    .replace(")", "\\)")
                    .replace("{", "\\{")
                    .replace("}", "\\}")
                    .replace("!", "\\!")
                    .replace("&", "\\&");

                if q.is_empty() {
                    q = "''".to_string();
                }

                Ok(q)
            }
            Self::Other(s) => {
                let a = pop(args);
                let formatted = match sprintf::sprintf!(&s, a) {
                    Ok(res) => res,
                    Err(e) => {
                        let msg = format!("{} {} {}", &e, &s, &a);
                        return Err(ExecError::Other(msg));
                    }
                };

                Ok(formatted)
            }
            Self::EscapedOctet(s) => esc_to_octet(s),
            Self::EscapedHex(s) => esc_to_hex(s),
            Self::EscapedUnicode(s) => esc_to_unicode(s, is_utf),
            Self::EscapedChar(c) => Ok(esc_to_str(*c)),
            Self::Normal(s) => Ok(s.clone()),
        }
    }
}

fn pop(args: &mut Vec<String>) -> String {
    match args.is_empty() {
        true => "".to_string(),
        false => args.remove(0),
    }
}

fn esc_to_str(c: char) -> String {
    match c {
        'a' => char::from(7).to_string(),
        'b' => char::from(8).to_string(),
        'e' | 'E' => char::from(27).to_string(),
        'f' => char::from(12).to_string(),
        'n' => '\n'.to_string(),
        'r' => '\r'.to_string(),
        't' => '\t'.to_string(),
        'v' => char::from(11).to_string(),
        '\\' => '\\'.to_string(),
        '\'' => '\''.to_string(),
        '"' => '"'.to_string(),
        c => ("\\".to_owned() + &c.to_string()).to_string(),
    }
}

fn esc_to_octet(s: &str) -> Result<String, ExecError> {
    let oct = (u32::from_str_radix(s, 8).unwrap() % 256) as u8;

    let ans = if oct < 128 {
        char::from(oct).to_string()
    } else {
        char::from_u32(0xE000 + oct as u32)
            .expect("printf internal error")
            .to_string()
    };

    Ok(ans)
}

fn esc_to_hex(s: &str) -> Result<String, ExecError> {
    let hex = (u32::from_str_radix(s, 16).unwrap() % 256) as u8;

    let ans = if hex < 128 {
        char::from(hex).to_string()
    } else {
        char::from_u32(0xE000 + hex as u32)
            .expect("printf internal error")
            .to_string()
    };

    Ok(ans)
}

fn esc_to_unicode(s: &str, is_utf: bool) -> Result<String, ExecError> {
    let num = u32::from_str_radix(s, 16).unwrap();
    if num == 0 || num >= 0x80000000 {
        return Ok(String::new());
    }

    if !is_utf && num < 256 {
        return esc_to_hex(s);
    }

    match char::from_u32(num) {
        Some(c) => Ok(c.to_string()),
        None => Err(ExecError::Other("Invalid unicode number".to_string())),
    }
}

fn replace_escape(s: &str) -> String {
    let mut ans = String::new();
    let mut esc = false;

    for ch in s.chars() {
        if esc || ch == '\\' {
            if esc {
                ans.push_str(&esc_to_str(ch));
            }
            esc = !esc;
            continue;
        }

        ans.push(ch);
    }
    ans
}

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

fn parse(pattern: &str, b: bool) -> Vec<PrintfToken> {
    let mut remaining = pattern.to_string();
    let mut ans = vec![];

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
                    Some('f') => PrintfToken::F(num_part),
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

fn format(pattern: &str, args: &mut Vec<String>, is_utf: bool) -> Result<String, ExecError> {
    let mut ans = String::new();

    let mut tokens = parse(pattern, false);
    let mut fin = true;

    for tok in tokens.iter_mut() {
        if tok.continue_() {
            fin = false;
        }
        ans += &tok.render_value(args, is_utf)?;
    }

    if !args.is_empty()
        && !fin
        && let Ok(s) = format(pattern, args, is_utf)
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

fn printf_v(core: &mut ShellCore, args: &mut Vec<String>) -> i32 {
    if args[3] == "--" {
        args.remove(3);
    }


    let s = match format(&args[3], &mut args[4..].to_vec(), utf_or_not(core)) {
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

    let s = match format(&args[1], &mut args[2..].to_vec(), utf_or_not(core)) {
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
