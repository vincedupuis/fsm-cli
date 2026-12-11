//! The repo's tasks, run with `cargo xtask <task>` (the alias in `.cargo/config.toml`).
//!
//! `install`: builds `fsm` (release) and copies it, with `templates/` next to it, where `-t <name>` finds them, into
//! Cargo's `bin` folder (`$CARGO_HOME/bin`, by default `~/.cargo/bin`), which rustup puts on the PATH.
//!
//! `uninstall`: removes what `install` copied: `fsm` and the files of this repo's `templates/` from `templates/` in
//! Cargo's `bin` folder, then that folder if nothing else is left in it.
//!
//! `verify <fsm>`: checks a built `fsm` executable, such as the one a release ships, with the `templates/` folder next to
//! it: `--version` prints the package's version, and `fsm write` writes and reports for every machine of
//! `tests/cases/examples` and `docs/conformance`, with each bundled template, what `tests/generated` holds (fsm's
//! version and the generator hash aside, as there). The release checks each platform's executable this way, on that
//! platform.
//!
//! `deps`: prints the crates `fsm` is built from, on every platform, as a Markdown table (name, version, license,
//! repository), from `Cargo.lock`. The release attaches it as `fsm-dependencies-<version>.md`.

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
        ["verify", fsm] => verify(Path::new(fsm)),
        ["deps"] => deps(),
        _ => {
            eprintln!("Usage: cargo xtask install | uninstall | verify <fsm executable> | deps");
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

/// The repo's folder.
fn root() -> Result<PathBuf, String> {
    Ok(Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("no repo folder")?.to_path_buf())
}

/// The package's version, from `Cargo.toml`.
fn package_version(root: &Path) -> Result<String, String> {
    let toml = fs::read_to_string(root.join("Cargo.toml")).map_err(|e| format!("Cargo.toml: {e}"))?;
    toml.lines()
        .find_map(|l| l.strip_prefix("version = \"").and_then(|v| v.strip_suffix('"')))
        .map(str::to_string)
        .ok_or_else(|| "no version in Cargo.toml".to_string())
}

/// Every file under `dir`, by its path relative to it (`/`-separated), line ends as LF.
fn files_under(dir: &Path, prefix: &str, out: &mut Vec<(String, String)>) -> Result<(), String> {
    let Ok(entries) = fs::read_dir(dir) else { return Ok(()) };
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        let name = format!("{prefix}{}", path.file_name().ok_or("no file name")?.to_string_lossy());
        if path.is_dir() {
            files_under(&path, &format!("{name}/"), out)?;
        } else {
            let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            out.push((name, text.replace("\r\n", "\n")));
        }
    }
    Ok(())
}

/// The generator hash written in `text` (`generator hash <16 hex digits>`), if any.
fn generator_hash(text: &str) -> Option<&str> {
    let at = text.find("generator hash ")? + "generator hash ".len();
    text.get(at..at + 16).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn verify(fsm: &Path) -> Result<(), String> {
    let root = root()?;
    let fsm = fs::canonicalize(fsm).map_err(|e| format!("{}: {e}", fsm.display()))?;
    let version = package_version(&root)?;
    let out = Command::new(&fsm).arg("--version").output().map_err(|e| format!("{}: {e}", fsm.display()))?;
    let printed = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if printed != version {
        return Err(format!("{} --version prints '{printed}', not the package's version {version}", fsm.display()));
    }
    let work = env::temp_dir().join(format!("fsm-verify-{}", std::process::id()));
    let mut failed = Vec::new();
    let mut checked = 0;
    for template in ["sml", "ts"] {
        for folder in ["tests/cases/examples", "docs/conformance"] {
            let dir = root.join(folder);
            let short = Path::new(folder).file_name().ok_or("no folder name")?.to_string_lossy().into_owned();
            let mut names: Vec<String> = fs::read_dir(&dir)
                .map_err(|e| format!("{}: {e}", dir.display()))?
                .flatten()
                .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".fsm").map(str::to_string))
                .collect();
            names.sort();
            for name in names {
                let out_dir = work.join(template).join(&short).join(&name);
                // A bare template name: the one in templates/ next to the executable, as shipped.
                let o = Command::new(&fsm)
                    .args(["write", &format!("{name}.fsm"), "-t", template, "-o"])
                    .arg(&out_dir)
                    .current_dir(&dir)
                    .output()
                    .map_err(|e| format!("{}: {e}", fsm.display()))?;
                let mut got = Vec::new();
                files_under(&out_dir, "", &mut got)?;
                let hash = got.iter().find_map(|(_, text)| generator_hash(text)).map(str::to_string);
                let normalize = |text: &str| {
                    let text = text.replace(&format!("fsm {version} "), "fsm <version> ");
                    match &hash {
                        Some(h) => text.replace(h.as_str(), "<generator-hash>"),
                        None => text,
                    }
                };
                let mut got: Vec<(String, String)> = got.iter().map(|(p, t)| (p.clone(), normalize(t))).collect();
                let stderr = String::from_utf8_lossy(&o.stderr).replace("\r\n", "\n");
                let code = o.status.code().map_or("none".to_string(), |c| c.to_string());
                got.push(("issues.txt".to_string(), format!("{stderr}exit code {code}\n")));
                got.sort();
                let mut expected = Vec::new();
                files_under(&root.join("tests/generated").join(template).join(&short).join(&name), "", &mut expected)?;
                expected.sort();
                checked += 1;
                if got != expected {
                    failed.push(format!("{template}/{short}/{name}"));
                }
            }
        }
    }
    let _ = fs::remove_dir_all(&work);
    if !failed.is_empty() {
        return Err(format!("{} writes differently from tests/generated: {}", fsm.display(), failed.join(", ")));
    }
    println!("{} {version}: {checked} machines written as tests/generated holds them", fsm.display());
    Ok(())
}

fn deps() -> Result<(), String> {
    let root = root()?;
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let out = Command::new(cargo)
        .args(["tree", "--locked", "-p", "fsm-cli", "-e", "normal", "--target", "all", "--prefix", "none"])
        .args(["--format", "{p}|{l}|{r}"])
        .current_dir(&root)
        .output()
        .map_err(|e| format!("cargo tree: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo tree failed: {}", String::from_utf8_lossy(&out.stderr)));
    }
    let mut rows: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.starts_with("fsm-cli "))
        .map(|l| {
            let l = l.strip_suffix(" (*)").unwrap_or(l);
            let mut parts = l.splitn(3, '|');
            let package = parts.next().unwrap_or_default();
            let (license, repository) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
            let (name, rest) = package.split_once(' ').unwrap_or((package, ""));
            let version = rest.split_whitespace().next().unwrap_or_default().trim_start_matches('v');
            let kind = if rest.contains("(proc-macro)") { " (build time)" } else { "" };
            format!("| {name}{kind} | {version} | {license} | {repository} |")
        })
        .collect();
    rows.sort();
    rows.dedup();
    println!("# Dependencies of fsm {}\n", package_version(&root)?);
    println!(
        "The crates `fsm` is built from, on every platform (Cargo.lock). Build-time crates run when it is compiled only.\n"
    );
    println!("| Crate | Version | License | Repository |\n| --- | --- | --- | --- |");
    for r in rows {
        println!("{r}");
    }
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
