//! `fsm`, a command-line tool for UML state machines: `fsm <command> [options]`. One module per command.

mod check;
mod export;
mod write;

use std::path::PathBuf;
use std::process::ExitCode;

use fsm_cli::generate::FileIssue;
use fsm_cli::paths::expand_glob;

const USAGE: &str = "Usage: fsm <command> [options]

A command-line tool for UML state machines (.fsm files).

Commands:
  check    Validates state machines.
  write    Generates code from state machines with a Jinja template.
  export   Draws a state machine as an SVG or PNG image.

Run 'fsm <command> --help' for the options of a command.

Options:
  -h, --help     Show this help.
  -v, --version  Show the version.";

/// Why the program stops.
#[derive(Debug, PartialEq)]
pub enum Failure {
    /// Bad usage: exit code 2. `command` names the help that explains it (`write`, `check`, `export`, or "" for
    /// `fsm --help`).
    Usage { message: String, command: &'static str },
    /// Exit code 1.
    Error(String),
}

fn version() {
    println!("{}", env!("CARGO_PKG_VERSION"));
}

/// The files matching the patterns given to `command`, without duplicates.
fn sources(patterns: &[String], command: &'static str) -> Result<Vec<PathBuf>, Failure> {
    let mut files: Vec<PathBuf> = Vec::new();
    for p in patterns {
        let found = expand_glob(p);
        if found.is_empty() {
            return Err(Failure::Usage { message: format!("No files match '{p}'."), command });
        }
        for f in found {
            if !files.contains(&f) {
                files.push(f);
            }
        }
    }
    Ok(files)
}

/// `file:line: severity: message`, the format editors and CI problem matchers understand.
fn report(issues: &[FileIssue]) {
    for i in issues {
        eprintln!("{}:{}: {}: {}", i.file, i.line, i.severity.as_str(), i.message);
    }
}

/// Runs the command line (without the program's name).
fn run(argv: &[String]) -> Result<(), Failure> {
    let usage = |message: String| Failure::Usage { message, command: "" };
    let Some(command) = argv.first() else {
        return Err(usage("No command given.".to_string()));
    };
    let args = &argv[1..];
    match command.as_str() {
        "check" => check::main(args),
        "write" => write::main(args),
        "export" => export::main(args),
        "-h" | "--help" => {
            println!("{USAGE}");
            Ok(())
        }
        "-v" | "--version" => {
            version();
            Ok(())
        }
        a if a.starts_with('-') => Err(usage(format!("Unknown option {a}."))),
        a => Err(usage(format!("Unknown command '{a}'."))),
    }
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match run(&argv) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage { message, command }) => {
            let help = if command.is_empty() { "fsm --help".to_string() } else { format!("fsm {command} --help") };
            eprintln!("fsm: {message}\nRun '{help}' for usage.");
            ExitCode::from(2)
        }
        Err(Failure::Error(message)) => {
            eprintln!("fsm: {message}");
            ExitCode::from(1)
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
    fn commands() {
        let usage = |m: &str| Err(Failure::Usage { message: m.to_string(), command: "" });
        assert_eq!(run(&args(&[])), usage("No command given."));
        assert_eq!(run(&args(&["generate"])), usage("Unknown command 'generate'."));
        assert_eq!(run(&args(&["diff", "a.fsm", "b.fsm"])), usage("Unknown command 'diff'."));
        assert_eq!(run(&args(&["merge"])), usage("Unknown command 'merge'."));
        assert_eq!(run(&args(&["x.fsm", "-t", "ts"])), usage("Unknown command 'x.fsm'."));
        assert_eq!(run(&args(&["--template", "ts"])), usage("Unknown option --template."));
    }
}
