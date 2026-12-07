//! `fsm export <file> --out <image>`: draws a state machine (its `.fsm` file, with the layout file beside it) as an
//! SVG or PNG image.

use std::path::{Path, PathBuf};

use fsm_cli::format::{is_old_format, read_machine};
use fsm_cli::generate::FileIssue;
use fsm_cli::layout::read_layout;
use fsm_cli::paths::{absolute, display};
use fsm_cli::svg;
use fsm_cli::validation::Severity;

use crate::{Failure, report};

const USAGE: &str = "Usage: fsm export <file> --out <image>

Draws a UML state machine (a .fsm file) as an image, with the places of its
layout file (<Name>.fsm.layout beside it) when it has one: elements without
a place are placed automatically. The layout file's problems are reported as
warnings.

Options:
  -o, --out <image>  The image to write: .svg, or .png (drawn at twice the
                     SVG's size, at most 16384 pixels a side).
  -h, --help         Show this help.

Exit codes: 0 written, 1 the machine can't be read or the image can't be
written, 2 bad usage.";

#[derive(Debug, PartialEq)]
enum Format {
    Svg,
    Png,
}

#[derive(Debug, PartialEq)]
enum Command {
    Help,
    Version,
    Run { file: String, out: String, format: Format },
}

fn parse_args(argv: &[String]) -> Result<Command, Failure> {
    let usage = |message: String| Failure::Usage { message, command: "export" };
    let mut files = Vec::new();
    let mut out = None;
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-v" | "--version" => return Ok(Command::Version),
            "-o" | "--out" => {
                i += 1;
                out = Some(argv.get(i).ok_or_else(|| usage(format!("{} needs a file.", argv[i - 1])))?.clone());
            }
            a if a.starts_with('-') && a != "-" => return Err(usage(format!("Unknown option {a}."))),
            a => files.push(a.to_string()),
        }
        i += 1;
    }
    if files.is_empty() && out.is_none() {
        return Ok(Command::Help);
    }
    let file = match files.len() {
        0 => return Err(usage("No .fsm file given.".to_string())),
        1 => files.remove(0),
        _ => return Err(usage("Give one .fsm file.".to_string())),
    };
    let Some(out) = out else { return Err(usage("No image given: --out <image>.".to_string())) };
    let lower = out.to_lowercase();
    let format = if lower.ends_with(".svg") {
        Format::Svg
    } else if lower.ends_with(".png") {
        Format::Png
    } else {
        return Err(usage(format!("The image must be a .svg or .png file: {out}.")));
    };
    Ok(Command::Run { file, out, format })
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
        Command::Run { file, out, format } => export(&absolute(&file), &absolute(&out), format),
    }
}

fn export(file: &Path, out: &Path, format: Format) -> Result<(), Failure> {
    let text = std::fs::read_to_string(file)
        .map_err(|_| Failure::Error(format!("{} does not exist or cannot be read.", display(file))))?;
    if is_old_format(&text) {
        return Err(Failure::Error(format!(
            "{} is in the old XMI format: fsm reads the JSON format only.",
            display(file)
        )));
    }
    let read = match read_machine(&text) {
        Ok(r) => r,
        Err(problems) => {
            let issues: Vec<FileIssue> = problems
                .into_iter()
                .map(|p| FileIssue {
                    file: display(file),
                    line: p.line,
                    id: String::new(),
                    severity: Severity::Error,
                    message: p.message,
                })
                .collect();
            report(&issues);
            return Err(Failure::Error(format!("{} can't be read; nothing was written.", display(file))));
        }
    };
    let mut layout_path = file.as_os_str().to_owned();
    layout_path.push(".layout");
    let layout_path = PathBuf::from(layout_path);
    let layout_text = std::fs::read_to_string(&layout_path).ok();
    let layout = read_layout(&read.model, layout_text.as_deref());
    let warnings: Vec<FileIssue> = layout
        .problems
        .iter()
        .chain(&layout.warnings)
        .map(|p| FileIssue {
            file: display(&layout_path),
            line: p.line,
            id: String::new(),
            severity: Severity::Warning,
            message: p.message.clone(),
        })
        .collect();
    report(&warnings);
    let svg = svg::svg(&read.model, &layout);
    let bytes = match format {
        Format::Svg => svg.into_bytes(),
        Format::Png => {
            svg::png(&svg).map_err(|e| Failure::Error(format!("{} can't be drawn as PNG: {e}", display(file))))?
        }
    };
    std::fs::write(out, bytes).map_err(|e| Failure::Error(format!("Cannot write {}: {e}", display(out))))?;
    println!("wrote {}", display(out));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn arguments() {
        let usage = |m: &str| Err(Failure::Usage { message: m.to_string(), command: "export" });
        assert_eq!(parse_args(&args(&[])), Ok(Command::Help));
        assert_eq!(parse_args(&args(&["a.fsm", "-h"])), Ok(Command::Help));
        assert_eq!(
            parse_args(&args(&["a.fsm", "-o", "a.svg"])),
            Ok(Command::Run { file: "a.fsm".into(), out: "a.svg".into(), format: Format::Svg })
        );
        assert_eq!(
            parse_args(&args(&["--out", "img/A.PNG", "a.fsm"])),
            Ok(Command::Run { file: "a.fsm".into(), out: "img/A.PNG".into(), format: Format::Png })
        );
        assert_eq!(parse_args(&args(&["a.fsm"])), usage("No image given: --out <image>."));
        assert_eq!(parse_args(&args(&["-o", "a.svg"])), usage("No .fsm file given."));
        assert_eq!(parse_args(&args(&["a.fsm", "b.fsm", "-o", "a.svg"])), usage("Give one .fsm file."));
        assert_eq!(
            parse_args(&args(&["a.fsm", "-o", "a.pdf"])),
            usage("The image must be a .svg or .png file: a.pdf.")
        );
        assert_eq!(parse_args(&args(&["a.fsm", "-o"])), usage("-o needs a file."));
        assert_eq!(parse_args(&args(&["a.fsm", "-t", "ts"])), usage("Unknown option -t."));
    }
}
