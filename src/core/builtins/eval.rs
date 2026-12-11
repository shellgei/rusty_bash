//SPDX-FileCopyrightText: 2024 Ryuichi Ueda <ryuichiueda@gmail.com>
//SPDX-FileCopyrightText: 2023 @caro@mi.shellgei.org
//SPDX-License-Identifier: BSD-3-Clause

use crate::{Feeder, Script, ShellCore};
//use crate::error::input::InputError;
use crate::error::parse::ParseError;

pub fn eval(core: &mut ShellCore, args: &[String]) -> i32 {
    let mut args = args.to_owned();
    args.remove(0);
    if !args.is_empty() && args[0] == "--" {
        args.remove(0);
    }

    let script = args.join(" ");
    let mut feeder = Feeder::new(&script);
    let lineno = match core.db.get_param("LINENO") {
        Ok(s) => s.parse::<usize>().unwrap_or_default(),
        _ => 0,
    };
    feeder.lineno += lineno - 1;

    match Script::parse(&mut feeder, core, false) {
        Ok(Some(mut s)) => {
            core.eval_level += 1;
            let _ = s.exec(core);
            core.eval_level -= 1;
        }
        Err(ParseError::UnexpectedSymbol(t)) => {
            return super::error_command_first(2, "eval", &From::from(ParseError::UnexpectedSymbol(t)), core);
            /*
            let lineno = core.db.get_param("LINENO").unwrap_or("0".to_string());
            let com = &core.db.position_parameters[0][0];
            eprintln!(
                "{}: eval: line {}: syntax error near unexpected token `{}'",
                com, &lineno, &t
            );
            eprintln!("{}: eval: line {}: `{}'", com, &lineno, &script);
            return 2;
            */
        }
        Err(e) => {
            return super::error_command_first(core.db.exit_status, "eval", &From::from(e), core);
            //e.print(core)
        },
        _ => {}
    }

    core.db.exit_status
}
