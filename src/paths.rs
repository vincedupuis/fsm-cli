//! Paths: resolving and displaying them, expanding glob
//! patterns (PowerShell and cmd don't expand them, so the program does).

use std::path::{Component, Path, PathBuf};

/// `p` with `/` separators.
pub fn slash(p: &str) -> String {
    p.replace('\\', "/")
}

/// `p` resolved against `base` (when relative) and normalized, without touching the file system (like Node's
/// `path.resolve`). The path is put back together from its parts rather than pushed: on Windows, pushing a part that
/// reads as a drive (`C:` of `/C:/work/Order.fsm`, a `/`-separated absolute path) would start a drive-relative path
/// (`C:work`) instead of adding a folder.
pub fn resolve(base: &Path, p: &str) -> PathBuf {
    let joined = base.join(p);
    let mut prefix = String::new();
    let mut root = false;
    let mut parts: Vec<String> = Vec::new();
    for c in joined.components() {
        match c {
            Component::Prefix(x) => prefix = x.as_os_str().to_string_lossy().into_owned(),
            Component::RootDir => root = true,
            Component::CurDir => {}
            Component::ParentDir => {
                if parts.pop().is_none() && !root && prefix.is_empty() {
                    parts.push("..".to_string());
                }
            }
            Component::Normal(x) => parts.push(x.to_string_lossy().into_owned()),
        }
    }
    let sep = std::path::MAIN_SEPARATOR_STR;
    PathBuf::from(format!("{prefix}{}{}", if root { sep } else { "" }, parts.join(sep)))
}

thread_local! {
    /// The current folder when there is no process (WebAssembly): set by `set_cwd`.
    static CWD: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

pub fn set_cwd(dir: Option<PathBuf>) {
    CWD.with(|c| *c.borrow_mut() = dir);
}

pub fn cwd() -> PathBuf {
    if let Some(dir) = CWD.with(|c| c.borrow().clone()) {
        return dir;
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
}

/// An absolute, normalized path from what the user typed.
pub fn absolute(p: &str) -> PathBuf {
    resolve(&cwd(), p)
}

/// How to show a path: relative to the current folder when inside it, `/`-separated.
pub fn display(p: &Path) -> String {
    match p.strip_prefix(cwd()) {
        Ok(rel) if !rel.as_os_str().is_empty() => slash(&rel.to_string_lossy()),
        _ => slash(&p.to_string_lossy()),
    }
}

// ------------------------------------------------------------------ globs

#[derive(Debug)]
enum Token {
    Char(char),
    /// `?`: one character but `/`.
    One,
    /// `*`: any characters but `/`.
    Star,
    /// `**` not followed by `/`: any characters.
    Any,
    /// `**/`: any number of folders.
    Folders,
    /// `[...]`, `[!...]`.
    Class {
        negated: bool,
        items: Vec<(char, char)>,
    },
}

fn tokenize(glob: &str) -> Vec<Token> {
    let chars: Vec<char> = glob.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '*' && chars.get(i + 1) == Some(&'*') {
            i += 1;
            if chars.get(i + 1) == Some(&'/') {
                i += 1;
                out.push(Token::Folders);
            } else {
                out.push(Token::Any);
            }
        } else if c == '*' {
            out.push(Token::Star);
        } else if c == '?' {
            out.push(Token::One);
        } else if c == '[' {
            match chars[i + 1..].iter().position(|&x| x == ']') {
                None => out.push(Token::Char('[')),
                Some(len) => {
                    let mut body = &chars[i + 1..i + 1 + len];
                    let negated = body.first() == Some(&'!');
                    if negated {
                        body = &body[1..];
                    }
                    let mut items = Vec::new();
                    let mut k = 0;
                    while k < body.len() {
                        if k + 2 < body.len() && body[k + 1] == '-' {
                            items.push((body[k], body[k + 2]));
                            k += 3;
                        } else {
                            items.push((body[k], body[k]));
                            k += 1;
                        }
                    }
                    out.push(Token::Class { negated, items });
                    i += len + 1;
                }
            }
        } else {
            out.push(Token::Char(c));
        }
        i += 1;
    }
    out
}

fn matches(tokens: &[Token], path: &[char]) -> bool {
    let Some((first, rest)) = tokens.split_first() else { return path.is_empty() };
    match first {
        Token::Char(c) => path.first() == Some(c) && matches(rest, &path[1..]),
        Token::One => path.first().is_some_and(|&c| c != '/') && matches(rest, &path[1..]),
        Token::Class { negated, items } => {
            path.first().is_some_and(|&c| {
                let inside = items.iter().any(|&(a, b)| a <= c && c <= b);
                inside != *negated
            }) && matches(rest, &path[1..])
        }
        Token::Star => {
            for n in 0..=path.len() {
                if matches(rest, &path[n..]) {
                    return true;
                }
                if n < path.len() && path[n] == '/' {
                    break;
                }
            }
            false
        }
        Token::Any => (0..=path.len()).any(|n| matches(rest, &path[n..])),
        Token::Folders => {
            // (?:.*/)? : nothing, or anything ending with a '/'
            matches(rest, path) || (0..path.len()).any(|n| path[n] == '/' && matches(rest, &path[n + 1..]))
        }
    }
}

fn has_magic(s: &str) -> bool {
    s.contains(['*', '?', '['])
}

/// The files matching `pattern` (`*`, `?`, `[...]`, `**`), sorted; the path itself when it has no wildcards.
pub fn expand_glob(pattern: &str) -> Vec<PathBuf> {
    let p = slash(pattern);
    if !has_magic(&p) {
        return vec![absolute(&p)];
    }
    let parts: Vec<&str> = p.split('/').collect();
    let first = parts.iter().position(|s| has_magic(s)).unwrap();
    let base = parts[..first].join("/");
    let base = if !base.is_empty() {
        base
    } else if p.starts_with('/') {
        "/".to_string()
    } else {
        ".".to_string()
    };
    let rest = parts[first..].join("/");
    let tokens = tokenize(&rest);
    let mut out = Vec::new();
    fn walk(dir: &Path, rel: &str, tokens: &[Token], out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == "node_modules" || name.starts_with('.') {
                continue;
            }
            let full = dir.join(&name);
            let r = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            if std::fs::metadata(&full).is_ok_and(|m| m.is_dir()) {
                walk(&full, &r, tokens, out);
            } else if matches(tokens, &r.chars().collect::<Vec<_>>()) {
                out.push(full);
            }
        }
    }
    walk(&absolute(&base), "", &tokens, &mut out);
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(glob: &str, path: &str) -> bool {
        matches(&tokenize(glob), &path.chars().collect::<Vec<_>>())
    }

    #[test]
    fn globs() {
        assert!(m("*.fsm", "a.fsm"));
        assert!(!m("*.fsm", "x/a.fsm"));
        assert!(m("**/*.fsm", "a.fsm"));
        assert!(m("**/*.fsm", "x/y/a.fsm"));
        assert!(m("x/**", "x/y/a.fsm"));
        assert!(m("[a-c]?.fsm", "bz.fsm"));
        assert!(!m("[!a-c]?.fsm", "bz.fsm"));
    }

    #[test]
    fn resolving() {
        assert_eq!(resolve(Path::new("/a/b"), "../c/./d.fsm"), PathBuf::from("/a/c/d.fsm"));
        assert_eq!(resolve(Path::new("/a"), "/x/../y"), PathBuf::from("/y"));
        assert_eq!(resolve(Path::new("/"), "../a"), PathBuf::from("/a"));
        // A `/`-separated absolute path with a drive keeps it as its first folder, on every system.
        assert_eq!(
            slash(&resolve(Path::new("/C:/work/sub"), "../Payment.fsm").to_string_lossy()),
            "/C:/work/Payment.fsm"
        );
        assert_eq!(slash(&resolve(Path::new("/C:/work"), "Order.fsm").to_string_lossy()), "/C:/work/Order.fsm");
    }

    #[cfg(windows)]
    #[test]
    fn resolving_windows_paths() {
        assert_eq!(resolve(Path::new(r"C:\work\sub"), r"..\Payment.fsm"), PathBuf::from(r"C:\work\Payment.fsm"));
        assert_eq!(resolve(Path::new(r"C:\work"), r"D:\other\x.fsm"), PathBuf::from(r"D:\other\x.fsm"));
        assert_eq!(resolve(Path::new(r"\\server\share\a"), "b.fsm"), PathBuf::from(r"\\server\share\a\b.fsm"));
    }
}
