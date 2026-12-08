//! The repo's tasks, run with `cargo xtask <task>` (the alias in `.cargo/config.toml`).
//!
//! `install`: builds `fsm` (release) and copies it, with `templates/` next to it, where `-t <name>` finds them, into
//! Cargo's `bin` folder (`$CARGO_HOME/bin`, by default `~/.cargo/bin`), which rustup puts on the PATH.
//!
//! `uninstall`: removes what `install` copied: `fsm` and the files of this repo's `templates/` from `templates/` in
//! Cargo's `bin` folder, then that folder if nothing else is left in it.

use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["install"] => install(),
        ["uninstall"] => uninstall(),
        _ => {
            eprintln!("Usage: cargo xtask install | uninstall");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn install() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("no repo folder")?.to_path_buf();
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .args(["build", "--release", "--bin", "fsm"])
        .current_dir(&root)
        .status()
        .map_err(|e| format!("cargo build: {e}"))?;
    if !status.success() {
        return Err("cargo build failed".into());
    }

    let bin = cargo_bin()?;
    fs::create_dir_all(&bin).map_err(|e| format!("{}: {e}", bin.display()))?;
    let exe = format!("fsm{}", env::consts::EXE_SUFFIX);
    let target_dir = env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| root.join("target"));
    copy(&target_dir.join("release").join(&exe), &bin.join(&exe))?;

    let templates = bin.join("templates");
    fs::create_dir_all(&templates).map_err(|e| format!("{}: {e}", templates.display()))?;
    let source = root.join("templates");
    let entries = fs::read_dir(&source).map_err(|e| format!("{}: {e}", source.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", source.display()))?.path();
        if path.is_file() {
            copy(&path, &templates.join(path.file_name().ok_or("no file name")?))?;
        }
    }

    println!("Installed {} and {}", bin.join(&exe).display(), templates.display());
    Ok(())
}

fn uninstall() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("no repo folder")?.to_path_buf();
    let bin = cargo_bin()?;
    let mut removed = Vec::new();
    let exe = bin.join(format!("fsm{}", env::consts::EXE_SUFFIX));
    if remove(&exe)? {
        removed.push(exe.display().to_string());
    }

    // Only the files this repo installs: another tool's files in the folder are kept.
    let templates = bin.join("templates");
    let source = root.join("templates");
    let entries = fs::read_dir(&source).map_err(|e| format!("{}: {e}", source.display()))?;
    let mut files = 0;
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", source.display()))?.path();
        if path.is_file() && remove(&templates.join(path.file_name().ok_or("no file name")?))? {
            files += 1;
        }
    }
    if files > 0 {
        removed.push(format!("{files} templates from {}", templates.display()));
    }
    let mut kept = false;
    match fs::remove_dir(&templates) {
        Ok(()) => removed.push(templates.display().to_string()),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(_) if fs::read_dir(&templates).is_ok_and(|mut d| d.next().is_some()) => kept = true,
        Err(e) => return Err(format!("{}: {e}", templates.display())),
    }

    if removed.is_empty() {
        println!("fsm is not installed in {}", bin.display());
    } else {
        println!("Removed {}", removed.join(", "));
    }
    if kept {
        println!("Kept {}: it holds other files", templates.display());
    }
    Ok(())
}

/// Removes file `path`: false when there is none.
fn remove(path: &Path) -> Result<bool, String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// `$CARGO_HOME/bin`, else `~/.cargo/bin`.
fn cargo_bin() -> Result<PathBuf, String> {
    if let Some(home) = env::var_os("CARGO_HOME") {
        return Ok(PathBuf::from(home).join("bin"));
    }
    let home = env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).ok_or("no home folder")?;
    Ok(PathBuf::from(home).join(".cargo").join("bin"))
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    fs::copy(from, to).map(|_| ()).map_err(|e| format!("copying {} to {}: {e}", from.display(), to.display()))
}
