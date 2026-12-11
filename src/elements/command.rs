//SPDX-FileCopyrightText: 2023 Ryuichi Ueda <ryuichiueda@gmail.com>
//SPDX-License-Identifier: BSD-3-Clause

pub mod arithmetic;
pub mod brace;
pub mod case;
pub mod coproc;
pub mod r#for;
pub mod function_def;
pub mod r#if;
pub mod paren;
pub mod repeat;
pub mod select;
pub mod simple;
pub mod test;
pub mod until;
pub mod r#while;

use self::arithmetic::ArithmeticCommand;
use self::brace::BraceCommand;
use self::case::CaseCommand;
use self::coproc::Coprocess;
use self::r#for::ForCommand;
use self::function_def::FunctionDefinition;
use self::r#if::IfCommand;
use self::paren::ParenCommand;
use self::repeat::RepeatCommand;
use self::select::SelectCommand;
use self::simple::SimpleCommand;
use self::test::TestCommand;
use self::until::UntilCommand;
use self::r#while::WhileCommand;
use super::io::redirect::Redirect;
use super::{Pipe, io};
use crate::error::exec::ExecError;
use crate::error::parse::ParseError;
use crate::utils::exit;
use crate::{Feeder, Script, ShellCore, proc_ctrl};
use nix::unistd;
use nix::unistd::{ForkResult, Pid};
use std::fmt;
use std::fmt::Debug;

impl Debug for dyn Command {
    fn fmt(&self, fmt: &mut fmt::Formatter) -> fmt::Result {
        fmt.debug_struct("COMMAND").finish()
    }
}

impl Clone for Box<dyn Command> {
    fn clone(&self) -> Box<dyn Command> {
        self.boxed_clone()
    }
}

pub trait Command {
    fn exec(&mut self, core: &mut ShellCore, pipe: &mut Pipe) -> Result<Option<Pid>, ExecError> {
        if core.break_counter > 0 || core.continue_counter > 0 {
            return Ok(None);
        }

        core.db
            .set_param("LINENO", &self.get_lineno().to_string(), None)?;
        if self.force_fork() || (!pipe.lastpipe && pipe.is_connected()) {
            self.fork_exec(core, pipe)
        } else {
            pipe.connect_lastpipe(core)?;
            self.nofork_exec(core)
        }
    }

    fn fork_exec_child(&mut self, core: &mut ShellCore, pipe: &mut Pipe) -> Result<(), ExecError> {
        core.initialize_as_subshell(Pid::from_raw(0), pipe.pgid);
        io::connect(pipe, self.get_redirects(), core)?;
        self.run(core, true)
    }

    fn fork_exec(
        &mut self,
        core: &mut ShellCore,
        pipe: &mut Pipe,
    ) -> Result<Option<Pid>, ExecError> {
        match unsafe { unistd::fork() } {
            Ok(ForkResult::Child) => {
                if let Err(e) = self.fork_exec_child(core, pipe) {
                    e.print(core);
                    core.db.exit_status = 1;
                }

                exit::normal(core)
            }
            Ok(ForkResult::Parent { child }) => {
                proc_ctrl::set_pgid(core, child, pipe.pgid);
                pipe.parent_close(core);
                Ok(Some(child))
            }
            Err(e) => Err(ExecError::Errno("command".to_string(), e)),
        }
    }

    fn nofork_exec(&mut self, core: &mut ShellCore) -> Result<Option<Pid>, ExecError> {
        let mut result = Ok(None);

        for r in self.get_redirects().iter_mut() {
            if let Err(e) = r.connect(true, core) {
                result = Err(e);
            }
        }

        if result.is_ok() {
            let _ = self.run(core, false);
        } else {
            core.db.exit_status = 1;
        }
        for r in self.get_redirects().iter_mut().rev() {
            r.restore(core)?;
        }
        result
    }

    fn run(&mut self, _: &mut ShellCore, fork: bool) -> Result<(), ExecError>;
    fn get_text(&self) -> String;
    fn get_one_line_text(&self) -> String {
        self.get_text().replace("\n", " ")
    }
    fn get_redirects(&mut self) -> &mut Vec<Redirect>;
    fn get_lineno(&mut self) -> usize;
    fn set_force_fork(&mut self);
    fn boxed_clone(&self) -> Box<dyn Command>;
    fn force_fork(&self) -> bool;

    fn read_heredoc(
        &mut self,
        feeder: &mut Feeder,
        core: &mut ShellCore,
    ) -> Result<(), ParseError> {
        let lineno = self.get_lineno();
        for r in self.get_redirects().iter_mut() {
            if r.called_as_heredoc {
                continue;
            }
            if r.symbol == "<<" || r.symbol == "<<-" {
                r.called_as_heredoc = true;
                r.eat_heredoc(feeder, core, lineno)?;
                let mut tmp = String::new();
                eat_blank_with_comment(feeder, core, &mut tmp);
            }
        }
        Ok(())
    }

    fn pretty_print(&mut self, indent_num: usize) {
        for _ in 0..indent_num {
            print!("    ");
        }
        print!("{}", &self.get_text());
    }
}

pub fn eat_inner_script(
    feeder: &mut Feeder,
    core: &mut ShellCore,
    left: &str,
    right: Vec<&str>,
    ans: &mut Option<Script>,
    permit_empty: bool,
) -> Result<bool, ParseError> {
    if !feeder.starts_with(left) {
        return Ok(false);
    }
    feeder.nest.push((
        left.to_string(),
        right.iter().map(|e| e.to_string()).collect(),
    ));
    feeder.consume(left.len());
    let result_script = Script::parse(feeder, core, permit_empty);
    feeder.nest.pop();
    *ans = result_script?;
    Ok(ans.is_some())
}

pub fn eat_blank_with_comment(
    feeder: &mut Feeder,
    core: &mut ShellCore,
    ans_text: &mut String,
) -> bool {
    let blank_len = feeder.scanner_blank(core);
    *ans_text += &feeder.consume(blank_len);

    let comment_len = feeder.scanner_comment();
    if comment_len + blank_len == 0 {
        return false;
    }
    *ans_text += &feeder.consume(comment_len);
    true
}

pub fn eat_blank_lines(
    feeder: &mut Feeder,
    core: &mut ShellCore,
    ans_text: &mut String,
) -> Result<(), ParseError> {
    loop {
        eat_blank_with_comment(feeder, core, ans_text);
        if feeder.starts_with("\n") {
            *ans_text += &feeder.consume(1);
            continue;
        }

        if feeder.is_empty() {
            feeder.feed_additional_line(core)?;
            continue;
        }

        return Ok(());
    }
}

fn eat_redirect(
    feeder: &mut Feeder,
    core: &mut ShellCore,
    ans: &mut Vec<Redirect>,
    ans_text: &mut String,
) -> bool {
    if let Some(r) = Redirect::parse(feeder, core) {
        *ans_text += &r.text.clone();
        ans.push(r);
        true
    } else {
        false
    }
}

pub fn eat_redirects(
    feeder: &mut Feeder,
    core: &mut ShellCore,
    ans_redirects: &mut Vec<Redirect>,
    ans_text: &mut String,
) -> Result<bool, ParseError> {
    let mut exist = false;
    let mut heredoc_counter = 0;
    loop {
        eat_blank_with_comment(feeder, core, ans_text);
        if !eat_redirect(feeder, core, ans_redirects, ans_text) {
            break;
        } else {
            if ans_redirects[ans_redirects.len()-1].text.starts_with("<<") {
                if ! ans_redirects[ans_redirects.len()-1].text.starts_with("<<<") {
                    heredoc_counter += 1;

                    if heredoc_counter > 16 {
                        return Err(ParseError::MaxHereDocCount);
                    }
                }
            }
            exist = true;
        }
    }

    Ok(exist)
}

pub fn parse(
    feeder: &mut Feeder,
    core: &mut ShellCore,
) -> Result<Option<Box<dyn Command>>, ParseError> {
    core.case_line.clear();

    if let Some(a) = FunctionDefinition::parse(feeder, core)? {
        Ok(Some(Box::new(a)))
    } else if let Some(a) = SimpleCommand::parse(feeder, core)? {
        Ok(Some(a))
    } else if let Some(a) = IfCommand::parse(feeder, core)? {
        Ok(Some(Box::new(a)))
    } else if let Some(a) = ArithmeticCommand::parse(feeder, core)? {
        Ok(Some(Box::new(a)))
    } else if let Some(a) = ParenCommand::parse(feeder, core, false)? {
        Ok(Some(Box::new(a)))
    } else if let Some(a) = BraceCommand::parse(feeder, core)? {
        Ok(Some(Box::new(a)))
    } else if let Some(a) = Coprocess::parse(feeder, core)? {
        Ok(Some(Box::new(a)))
    } else if let Some(a) = ForCommand::parse(feeder, core)? {
        Ok(Some(Box::new(a)))
    } else if let Some(a) = SelectCommand::parse(feeder, core)? {
        Ok(Some(Box::new(a)))
    } else if let Some(a) = WhileCommand::parse(feeder, core)? {
        Ok(Some(Box::new(a)))
    } else if let Some(a) = UntilCommand::parse(feeder, core)? {
        Ok(Some(Box::new(a)))
    } else if let Some(a) = RepeatCommand::parse(feeder, core)? {
        Ok(Some(Box::new(a)))
    } else if let Some(a) = CaseCommand::parse(feeder, core)? {
        Ok(Some(Box::new(a)))
    } else if let Some(a) = TestCommand::parse(feeder, core)? {
        Ok(Some(Box::new(a)))
    } else {
        Ok(None)
    }
}
