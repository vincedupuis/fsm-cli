//! The whole pipeline: read `.fsm` files (and the machines their submachine
//! states reference), validate them, build their code models and render them
//! with a template. The files are read through a callback: the file system
//! for the program, the request's files for the library (lib.rs).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::checked::Checked;
use crate::codemodel::{CodeModel, Options, to_code_model};
use crate::format::{is_old_format, read_machine};
use crate::layout::read_layout;
use crate::model::{FsmModel, MachineAtOnce, SubmachineInfo, VertexType, has_default_entry, machine_connection_points};
use crate::paths::{display, resolve};
use crate::render::{Renderer, TemplateError};
use crate::validation::{Severity, at_once, validate};

pub struct FileIssue {
    /// The file, as displayed.
    pub file: String,
    /// Line of the problem in the file (1 for the machine itself).
    pub line: usize,
    /// Id of the element, derived from the names (see format.rs; '' for the machine itself or a problem of the
    /// file's text or shape).
    pub id: String,
    pub severity: Severity,
    pub message: String,
}

/// A file to write, with the machine it was generated from.
pub struct GeneratedFile {
    pub path: String,
    pub content: String,
    /// The machine's `.fsm` file, as displayed (for a file shared by several machines, the first one).
    pub source: String,
    /// Its model hash (`ReadMachine::hash` in format.rs).
    pub model_hash: String,
    /// The hash of fsm's version and the template (`generator.hash`), for `--check`.
    pub generator_hash: String,
}

pub struct GenerateResult {
    pub files: Vec<GeneratedFile>,
    /// Validation problems and what the template reported.
    pub issues: Vec<FileIssue>,
}

pub enum GenerateError {
    /// Nothing was generated; `issues` say why (they may be empty).
    Failed {
        message: String,
        issues: Vec<FileIssue>,
    },
    Template(TemplateError),
}

impl GenerateError {
    fn new(message: String) -> GenerateError {
        GenerateError::Failed { message, issues: Vec::new() }
    }
}

struct Loaded {
    model: FsmModel,
    /// The model hash of the file.
    hash: String,
    /// Line of each element, by id.
    lines: HashMap<String, usize>,
    /// href as written in this model → path of the loaded machine.
    refs: Vec<(String, PathBuf)>,
    /// The machine checked by validation (None when it has errors).
    checked: Option<Checked>,
    code: Option<Rc<CodeModel>>,
    /// What entering the machine leads to at once (for the machines using it as a submachine).
    at_once: MachineAtOnce,
}

struct Loader<'r> {
    /// Reads a `.fsm` file (None: missing or unreadable).
    read: &'r dyn Fn(&Path) -> Option<String>,
    /// The machines read, by path (None: the file's text or shape has problems).
    loaded: HashMap<PathBuf, Option<Loaded>>,
    issues: Vec<FileIssue>,
    building: HashSet<PathBuf>,
    /// The machines being loaded, outermost first.
    loading: Vec<PathBuf>,
    /// The references (machine, its submachine) that lead back to the machine: each one is on a cycle of submachines.
    recursive: HashSet<(PathBuf, PathBuf)>,
    /// An old-format file was refused, which stops everything: its error isn't one submachine's problem.
    refused_old: bool,
    /// Whether each machine's layout file (`<path>.layout`), when there is one, is read too: its problems are
    /// warnings.
    layouts: bool,
}

impl Loader<'_> {
    /// Reads a machine and the machines its submachine states use, and validates it. A file that can't be read, or
    /// that is in the old format, stops everything; problems of a file's text or shape are its issues, and the
    /// machine is left out (Ok(false)).
    fn load(&mut self, path: &Path) -> Result<bool, GenerateError> {
        if let Some(known) = self.loaded.get(path) {
            // Still being loaded: every reference from it to here is on a cycle.
            if let Some(k) = self.loading.iter().position(|p| p == path) {
                let mut cycle = self.loading[k..].to_vec();
                cycle.push(path.to_path_buf());
                for w in cycle.windows(2) {
                    self.recursive.insert((w[0].clone(), w[1].clone()));
                }
            }
            return Ok(known.is_some());
        }
        let text = (self.read)(path)
            .ok_or_else(|| GenerateError::new(format!("{} does not exist or cannot be read.", display(path))))?;
        if is_old_format(&text) {
            self.refused_old = true;
            return Err(GenerateError::new(format!(
                "{} is in the old XMI format: fsm reads the JSON format only.",
                display(path)
            )));
        }
        let read = match read_machine(&text) {
            Ok(r) => r,
            Err(problems) => {
                for p in problems {
                    self.issues.push(FileIssue {
                        file: display(path),
                        line: p.line,
                        id: String::new(),
                        severity: Severity::Error,
                        message: p.message,
                    });
                }
                self.loaded.insert(path.to_path_buf(), None);
                return Ok(false);
            }
        };
        let hrefs: Vec<(String, String)> = read
            .model
            .vertices
            .iter()
            .filter(|v| v.vtype == VertexType::State)
            .filter_map(|v| v.submachine.clone().map(|s| (v.id.clone(), s)))
            .collect();
        self.loaded.insert(
            path.to_path_buf(),
            Some(Loaded {
                model: read.model,
                hash: read.hash,
                lines: read.lines,
                refs: Vec::new(),
                checked: None,
                code: None,
                at_once: MachineAtOnce::default(),
            }),
        );

        // Submachines, then validation with what is known about them.
        self.loading.push(path.to_path_buf());
        let mut info: HashMap<String, SubmachineInfo> = HashMap::new();
        for (vertex, href) in hrefs {
            if info.contains_key(&href) {
                continue;
            }
            let dir = path.parent().unwrap_or(Path::new("/"));
            let sub_path = resolve(dir, &href);
            let found = match self.load(&sub_path) {
                Ok(true) => true,
                Ok(false) => {
                    // Reported by the validator as a missing machine; say why.
                    let message = format!("{} is not a valid state machine file.", display(&sub_path));
                    self.issue(path, &vertex, message);
                    false
                }
                Err(GenerateError::Failed { message, issues }) if issues.is_empty() && !self.refused_old => {
                    self.issue(path, &vertex, message);
                    false
                }
                Err(e) => return Err(e),
            };
            if found {
                let loaded = self.loaded[&sub_path].as_ref().unwrap();
                let sub = &loaded.model;
                let found = SubmachineInfo {
                    found: true,
                    name: sub.name.clone(),
                    points: machine_connection_points(sub),
                    default_entry: has_default_entry(sub),
                    at_once: loaded.at_once.clone(),
                    recursive: self.recursive.contains(&(path.to_path_buf(), sub_path.clone())),
                };
                self.loaded.get_mut(path).unwrap().as_mut().unwrap().refs.push((href.clone(), sub_path));
                info.insert(href, found);
            } else {
                info.insert(href, SubmachineInfo::default());
            }
        }
        self.loading.pop();
        let l = self.loaded.get_mut(path).unwrap().as_mut().unwrap();
        l.at_once = at_once(&l.model, &info);
        let l = self.loaded.get_mut(path).unwrap().as_mut().unwrap();
        let validation = validate(&l.model, &info);
        l.checked = validation.checked;
        let l = self.loaded[path].as_ref().unwrap();
        for i in validation.issues {
            let line = l.lines.get(&i.id).copied().unwrap_or(1);
            self.issues.push(FileIssue {
                file: display(path),
                line,
                id: i.id,
                severity: i.severity,
                message: i.message,
            });
        }
        if self.layouts {
            self.check_layout(path);
        }
        Ok(true)
    }

    /// The problems of the layout file of the machine in `path`, when it has one, as warnings.
    fn check_layout(&mut self, path: &Path) {
        let mut layout_path = path.as_os_str().to_owned();
        layout_path.push(".layout");
        let layout_path = PathBuf::from(layout_path);
        let Some(text) = (self.read)(&layout_path) else { return };
        let model = &self.loaded[path].as_ref().unwrap().model;
        let layout = read_layout(model, Some(&text));
        for p in layout.problems.into_iter().chain(layout.warnings) {
            self.issues.push(FileIssue {
                file: display(&layout_path),
                line: p.line,
                id: String::new(),
                severity: Severity::Warning,
                message: p.message,
            });
        }
    }

    /// An error about the element `id` of the machine in `path`.
    fn issue(&mut self, path: &Path, id: &str, message: String) {
        let line = self.loaded[path].as_ref().and_then(|l| l.lines.get(id).copied()).unwrap_or(1);
        self.issues.push(FileIssue {
            file: display(path),
            line,
            id: id.to_string(),
            severity: Severity::Error,
            message,
        });
    }

    /// `N errors in the state machines`, when the machines have errors.
    fn errors(&self) -> Option<String> {
        let errors = self.issues.iter().filter(|i| i.severity == Severity::Error).count();
        (errors > 0)
            .then(|| format!("{errors} error{} in the state machine{}", plural(errors), plural(self.loaded.len())))
    }

    /// Stops the generation on the errors in the machines.
    fn failed(&mut self) -> GenerateError {
        let message = format!("{}; nothing was generated.", self.errors().unwrap_or_default());
        GenerateError::Failed { message, issues: std::mem::take(&mut self.issues) }
    }

    /// The code model of a loaded machine, its submachines' first.
    fn code_of(&mut self, path: &Path) -> Result<Rc<CodeModel>, GenerateError> {
        let l = self.loaded[path].as_ref().unwrap();
        if let Some(code) = &l.code {
            return Ok(code.clone());
        }
        if !self.building.insert(path.to_path_buf()) {
            return Err(GenerateError::new(format!(
                "{} uses itself as a submachine (directly or through other machines).",
                display(path)
            )));
        }
        let refs = l.refs.clone();
        let mut submachines = HashMap::new();
        for (href, sub) in refs {
            submachines.insert(href, self.code_of(&sub)?);
        }
        let l = self.loaded[path].as_ref().unwrap();
        let options = Options { submachines, source_file: display(path), model_hash: l.hash.clone() };
        let checked = l.checked.as_ref().expect("machines are generated only without validation errors");
        let mut code = to_code_model(checked, &options);
        code.point_ids = machine_points(&l.model);
        let code = Rc::new(code);
        self.loaded.get_mut(path).unwrap().as_mut().unwrap().code = Some(code.clone());
        self.building.remove(path);
        Ok(code)
    }
}

/// The ids of a machine's own points by their names in the file (the first of a name used twice), which connection
/// point references name: not rebuilt from the names, as an id already taken (a point named `initial`, beside the
/// machine's initial pseudostate) gets `~2`.
pub(crate) fn machine_points(model: &FsmModel) -> HashMap<String, String> {
    let top: HashSet<&str> = model.regions.iter().map(|r| r.id.as_str()).collect();
    let mut out = HashMap::new();
    for v in &model.vertices {
        if matches!(v.vtype, VertexType::EntryPoint | VertexType::ExitPoint) && top.contains(v.parent.as_str()) {
            out.entry(v.name.clone()).or_insert_with(|| v.id.clone());
        }
    }
    out
}

fn plural(n: usize) -> &'static str {
    if n > 1 { "s" } else { "" }
}

/// Generates the files of `sources` (absolute paths) with `renderer`.
pub fn generate(
    sources: &[PathBuf],
    renderer: &Renderer,
    read: &dyn Fn(&Path) -> Option<String>,
) -> Result<GenerateResult, GenerateError> {
    let mut loader = Loader {
        read,
        loaded: HashMap::new(),
        issues: Vec::new(),
        building: HashSet::new(),
        loading: Vec::new(),
        recursive: HashSet::new(),
        refused_old: false,
        layouts: false,
    };
    for s in sources {
        loader.load(s)?;
    }
    if loader.issues.iter().any(|i| i.severity == Severity::Error) {
        return Err(loader.failed());
    }

    let mut files: Vec<GeneratedFile> = Vec::new();
    let mut owner: HashMap<String, PathBuf> = HashMap::new();
    let mut done = HashSet::new();
    for path in sources {
        if !done.insert(path) {
            continue;
        }
        let code = loader.code_of(path)?;
        let (rendered, reported) = renderer.render(&code).map_err(GenerateError::Template)?;
        // What the template reports about this machine, as issues of its file.
        for r in reported {
            let line = loader.loaded[path].as_ref().and_then(|l| l.lines.get(&r.id).copied()).unwrap_or(1);
            loader.issues.push(FileIssue {
                file: display(path),
                line,
                id: r.id,
                severity: r.severity,
                message: r.message,
            });
        }
        for f in rendered {
            if let Some(other) = owner.get(&f.path) {
                // A file shared by several machines (a common header) is written once, when they agree on its content.
                if files.iter().find(|x| x.path == f.path).is_some_and(|x| x.content == f.content) {
                    continue;
                }
                return Err(GenerateError::new(format!(
                    "{} and {} both generate '{}': give the state machines different names.",
                    display(path),
                    display(other),
                    f.path
                )));
            }
            owner.insert(f.path.clone(), path.clone());
            files.push(GeneratedFile {
                path: f.path,
                content: f.content,
                source: display(path),
                model_hash: loader.loaded[path].as_ref().unwrap().hash.clone(),
                generator_hash: renderer.generator_hash().to_string(),
            });
        }
    }
    let errors = loader.issues.iter().filter(|i| i.severity == Severity::Error).count();
    if errors > 0 {
        let message = format!("The template reported {errors} error{}; nothing was generated.", plural(errors));
        return Err(GenerateError::Failed { message, issues: loader.issues });
    }
    Ok(GenerateResult { files, issues: loader.issues })
}

/// What `check` found.
pub struct CheckResult {
    /// The problems `fsm write` would report.
    pub issues: Vec<FileIssue>,
    /// `N errors in the state machines.`, when they have errors.
    pub errors: Option<String>,
}

/// Reads and validates `sources` (absolute paths) and the machines they use, without generating anything: the
/// problems `fsm write` would report, or why it would stop before validating (a missing file, an old one). With
/// `layouts`, each machine's layout file is read too, when it has one: its problems are warnings.
pub fn check(
    sources: &[PathBuf],
    read: &dyn Fn(&Path) -> Option<String>,
    layouts: bool,
) -> Result<CheckResult, String> {
    let mut loader = Loader {
        read,
        loaded: HashMap::new(),
        issues: Vec::new(),
        building: HashSet::new(),
        loading: Vec::new(),
        recursive: HashSet::new(),
        refused_old: false,
        layouts,
    };
    for s in sources {
        match loader.load(s) {
            Ok(_) => {}
            Err(GenerateError::Failed { message, .. }) => return Err(message),
            Err(GenerateError::Template(_)) => unreachable!("loading renders no template"),
        }
    }
    let errors = loader.errors().map(|e| format!("{e}."));
    Ok(CheckResult { issues: loader.issues, errors })
}
