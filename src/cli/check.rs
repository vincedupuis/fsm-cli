//! `fsm check <files...>`: reads UML state machines (`.fsm` files, JSON) and the machines their submachine states
//! use, and validates them, without generating anything.

use fsm_cli::generate::check;

use crate::{Failure, report, sources};

const USAGE: &str = "Usage: fsm check <files...>

Validates UML state machines (.fsm files) and the machines their submachine
states use, without generating anything: reports the problems fsm write
would report. Files can be glob patterns; quote them (\"models/**/*.fsm\") so
every shell passes them through unchanged.

Options:
  -h, --help  Show this help.

Exit codes: 0 no errors (warnings are reported too), 1 errors in the state
machines, 2 bad usage.";

#[derive(Debug, PartialEq)]
enum Command {
    Help,
    Version,
    Run(Vec<String>),
}

fn parse_args(argv: &[String]) -> Result<Command, Failure> {
    let mut files = Vec::new();
    for a in argv {
        match a.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-v" | "--version" => return Ok(Command::Version),
            a if a.starts_with('-') && a != "-" => {
                return Err(Failure::Usage { message: format!("Unknown option {a}."), command: "check" });
            }
            a => files.push(a.to_string()),
        }
    }
    Ok(if files.is_empty() { Command::Help } else { Command::Run(files) })
}

pub fn main(argv: &[String]) -> Result<(), Failure> {
    match parse_args(argv)? {
        Command::Help => {
            println!("{USAGE}");
            Ok(())
        }
        Command::Version => {
            crate::version();
            Ok(())
        }
        Command::Run(files) => {
            let result =
                check(&sources(&files, "check")?, &|p| std::fs::read_to_string(p).ok()).map_err(Failure::Error)?;
            report(&result.issues);
            match result.errors {
                Some(errors) => Err(Failure::Error(errors)),
                None => Ok(()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn arguments() {
        assert_eq!(parse_args(&args(&[])), Ok(Command::Help));
        assert_eq!(parse_args(&args(&["a.fsm", "-h"])), Ok(Command::Help));
        assert_eq!(parse_args(&args(&["-v"])), Ok(Command::Version));
        assert_eq!(parse_args(&args(&["a.fsm", "m/*.fsm"])), Ok(Command::Run(args(&["a.fsm", "m/*.fsm"]))));
        assert_eq!(
            parse_args(&args(&["a.fsm", "-t", "ts"])),
            Err(Failure::Usage { message: "Unknown option -t.".to_string(), command: "check" })
        );
    }
}
