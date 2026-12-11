//SPDX-FileCopyrightText: 2025 Ryuichi Ueda ryuichiueda@gmail.com
//SPDX-License-Identifier: BSD-3-Clause

use std::env;
use super::SimpleCommand;
use super::SubsArgType;
use crate::elements::Pipe;
use crate::elements::command::{Command, FunctionDefinition};
use crate::elements::substitution::Substitution;
use crate::error::exec::ExecError;
use crate::{Feeder, ShellCore};

pub fn run(com: &mut SimpleCommand, core: &mut ShellCore) -> Result<bool, ExecError> {
    let ans = run_function(&mut com.args, core)?
        || run_substitution_builtin(com, core)?
        || run_builtin(com, core)?;
    Ok(ans)
}

fn run_function(args: &mut [String], core: &mut ShellCore) -> Result<bool, ExecError> {
    match core.db.functions.get_mut(&args[0]) {
        Some(f) => {
            f.clone().run_as_command(args, core);
            return Ok(true);
        }
        None => {
            let export_name = "SUSH_FUNC_".to_owned() + &args[0] + "%%";
            if let Ok(f_text) = env::var(export_name) {
                if let Some(mut f) = FunctionDefinition::parse(&mut Feeder::new(&f_text), core)? {
                    if ! f.exec(core, &mut Pipe::new("dummy".to_string())).is_ok() {
                        return Err(ExecError::Other("invalid function".to_string()));
                    }else{
                        f.run_as_command(args, core);
                        return Ok(true);
                    }
                }
            }
        }
    }

    Ok(false)
}

pub fn run_builtin(com: &mut SimpleCommand, core: &mut ShellCore) -> Result<bool, ExecError> {
    if com.args.is_empty() {
        eprintln!("ShellCore::run_builtin");
        return Ok(false);
    }

    if !core.builtins.contains_key(&com.args[0]) {
        return Ok(false);
    }

    core.db.set_param("LINENO", &com.lineno.to_string(), None)?;
    let func = core.builtins[&com.args[0]];
    core.db.exit_status = func(core, &com.args[..]);
    core.now_herestring = false;
    Ok(true)
}

pub fn run_substitution_builtin(
    com: &mut SimpleCommand,
    core: &mut ShellCore,
) -> Result<bool, ExecError> {
    if !core.subst_builtins.contains_key(&com.args[0]) {
        return Ok(false);
    }

    let mut args = vec![com.args[0].clone()];
    let mut subs = vec![];
    for sub in com.substitutions_as_args.iter_mut() {
        match sub {
            SubsArgType::Subs(s) => subs.push((**s).clone()),
            SubsArgType::Other(w) => {
                for arg in w.eval(core)? {
                    if arg.starts_with("-") || arg.starts_with("+") {
                        args.push(arg);
                    } else {
                        other_to_subst(&arg, core, &mut subs)?;
                    }
                }
            }
        }
    }

    core.db.set_param("LINENO", &com.lineno.to_string(), None)?;
    let func = core.subst_builtins[&com.args[0]];
    core.db.exit_status = func(core, &args[..], &mut subs[..]);
    Ok(true)
}

fn other_to_subst(
    arg: &str,
    core: &mut ShellCore,
    subs: &mut Vec<Substitution>,
) -> Result<(), ExecError> {
    let mut f = Feeder::new(&arg.replace("$", "\\$"));

    if let Some(mut s) = Substitution::parse(&mut f, core, true, false)? {
        s.quoted = true;
        subs.push(s);
        return Ok(());
    }

    let mut s = Substitution::default();
    s.text = arg.to_string();
    s.left_hand.text = s.text.clone();
    s.left_hand.name = s.text.clone();
    s.quoted = true;
    subs.push(s);

    Ok(())
}
