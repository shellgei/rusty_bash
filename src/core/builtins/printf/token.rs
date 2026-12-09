//SPDX-FileCopyrightText: 2026 Ryuichi Ueda <ryuichiueda@gmail.com>
//SPDX-License-Identifier: BSD-3-Clause

use crate::error::arith::ArithError;
use crate::error::exec::ExecError;
use crate::utils::string_binary;

#[derive(Debug, Clone)]
pub enum PrintfToken {
    B(String),
    DI(String),
    F(String, char),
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
    pub fn continue_(&self) -> bool {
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

    fn padding_float(s: &mut String, fmt: String, period: char) {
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


        *s = format!("{}{}{}", int_part, period, frac_part);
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

    pub fn render_value(&mut self, args: &mut Vec<String>, lang: &str) -> Result<String, ExecError> {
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
            Self::F(fmt, period) => {
                let mut a = format!("{:.6}", Self::to_float(&pop(args))?);
                Self::padding_float(&mut a, fmt.clone(), *period);
                Ok(a)
            }
            Self::S(fmt) => {
                let mut a = pop(args);
                Self::padding(&mut a, fmt.clone(), false);
                Ok(a)
            }
            Self::B(fmt) => {
                let mut parsed = String::new();
                let mut tokens = super::parse(&pop(args), true, "");
                for tok in tokens.iter_mut() {
                    parsed += &tok.render_value(args, lang)?;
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
                let q = string_binary::format_error_msg(&q);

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
            Self::EscapedUnicode(s) => esc_to_unicode(s, lang),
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

fn esc_to_unicode(s: &str, lang: &str) -> Result<String, ExecError> {
    let num = u32::from_str_radix(s, 16).unwrap();
    if num == 0 || num >= 0x80000000 {
        return Ok(String::new());
    }

    if lang == "C" {
        let num = u32::from_str_radix(s, 16)?;
        let s = format!("\\u{:04X}", num);
        return Ok(s);
    }

    if !lang.contains("UTF") && num < 256 {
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
