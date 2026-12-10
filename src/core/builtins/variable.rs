//SPDX-FileCopyrightText: 2025 Ryuichi Ueda <ryuichiueda@gmail.com>
//SPDX-License-Identifier: BSD-3-Clause

mod print;
mod set_value;

use crate::elements::substitution::Substitution;
use crate::error::exec::ExecError;
use crate::utils::arg;
use crate::{ShellCore, env};

pub fn local(core: &mut ShellCore, args: &[String], subs: &mut [Substitution]) -> i32 {
    let args = args.to_owned();
    let scope = if core.db.get_scope_num() > 2 {
        core.db.get_scope_num() - 2 //The last element of data.parameters is for local itself.
    } else {
        let e = &ExecError::ValidOnlyInFunction;
        return super::error(1, &args[0], e, core);
    };

    if core.shopts.query("localvar_inherit") {
        subs.iter_mut().for_each(|e| e.localvar_inherit(core));
    }

    for sub in subs.iter_mut() {
        if let Err(e) = set_value::exec(core, sub, &args, scope) {
            e.print(core);
            return 1;
        }
    }

    0
}

pub fn declare(core: &mut ShellCore, args: &[String], subs: &mut [Substitution]) -> i32 {
    let mut args = arg::dissolve_options(args);
    arg::consume_arg("--", &mut args);

    if arg::has_option("-f", &args) {
        return print::f_option(core, &args, subs);
    } else if subs.is_empty() {
        return print::args_match(core, &args);
    } else if arg::consume_arg("-p", &mut args) {
        //declare -p hoge
        let mut names = subs.iter().map(|s| s.text.clone()).collect();
        return print::names_match(core, &mut names, &args);
    }

    let scope = core.db.get_scope_num() - 2;
    for sub in subs {
        if let Err(e) = set_value::exec(core, sub, &args, scope) {
            return super::error(1, &args[0], &e, core);
        }
    }
    0
}

pub fn export(core: &mut ShellCore, args: &[String], subs: &mut [Substitution]) -> i32 {
            //dbg!("{:?}", &args);
    let mut args = args.to_owned();
    let func = arg::consume_arg("-f", &mut args);

    for sub in subs.iter_mut() {
        let name = sub.left_hand.name.clone();
        if name.contains('=') || name.contains('/') {
            return super::error_(1, &args[0], &(name + ": cannot export"), core);
        }

        if func {
            if let Some(f) = core.db.functions.get(&name) {
                let name = "SUSH_FUNC_".to_owned() + &name + "%%";
                unsafe{ env::set_var(&name, f.text.clone())};
            }else{
                return super::error_(1, &args[0], &(name + ": not a function"), core);
            }
            continue;
        }

        let scope = core.db.get_scope_pos(&name).unwrap_or(0);
        args.push("-x".to_string());
        if let Err(e) = set_value::exec(core, sub, &args, scope) {
            e.print(core);
            return 1;
        }

        match core.db.get_param(&name) {
            Ok(v) => unsafe{ env::set_var(&name, v)},
            Err(e) => {
                e.print(core);
                return 1;
            }
        }
    }
    0
}

pub fn readonly(core: &mut ShellCore, args: &[String], subs: &mut [Substitution]) -> i32 {
    let args = arg::dissolve_options(args);

    if subs.is_empty() {
        let mut args = args.to_vec();
        args.push("-r".to_string());
        return print::args_match(core, &args);
    }

    for sub in subs {
        if sub.left_hand.index.is_some() {
            let e = ExecError::VariableInvalid(sub.left_hand.text.clone());
            return super::error(1, &args[0], &e, core);
        }

        let scope = core.db.get_scope_pos(&sub.left_hand.name).unwrap_or(0);

        if let Err(e) = set_value::exec(core, sub, &args, scope) {
            return super::error(1, &args[0], &e, core);
        }
        core.db.set_flag(&sub.left_hand.name, 'r', scope);
    }
    0
}
