//! Running each tool.

use std::fs;
use std::io::{self, Read as _};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use harness_core::call::{Call, Caller, Outcome, Output};
use harness_core::fact::{Batch, Fact};
use harness_core::id::{CallId, Digest, ValueId};
use harness_core::live::Live;
use harness_core::resource::{Change, Observation, Version};
use harness_core::value::Bytes;
use harness_pdf::{Pages, Part};
use harness_program::open::{SAME, changed, lines};
use regex::Regex;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use harness_limb::{Ran, Report, Running, lock};

use crate::record::replace;
use crate::shell::{self, Ended, Watched};
use crate::trunc::{Truncated, Truncator, recorded};
use crate::{Inner, absolute, canonical};

/// A command's time limit unless its call sets one: an agent's then moves to
/// the background, and a program's is stopped, since a program has nobody to
/// decide.
const AGENTS_LIMIT: u64 = 120_000;
const PROGRAMS_LIMIT: u64 = 900_000;

#[derive(Deserialize)]
struct Bash {
    command: String,
    grep: Option<String>,
    timeout_ms: Option<u64>,
}

#[derive(Deserialize)]
struct Read {
    path: String,
    offset: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct Write {
    path: String,
    content: String,
}

#[derive(Deserialize)]
struct Edit {
    path: String,
    edits: Vec<Replace>,
}

/// One replacement of an edit.
#[derive(Deserialize)]
struct Replace {
    old: String,
    new: String,
    #[serde(default)]
    all: bool,
}

/// The most text one `read` returns: whole lines, each numbered, until the
/// next would pass it. The tool's description states it.
pub(crate) const READ_BUDGET: usize = 64 * 1024;

/// Lines a failed edit's look starts before its `old`, in a file too
/// large to show whole.
const LEAD: usize = 20;

/// The largest file the tools take, since each holds the whole of it.
const FILE_LIMIT: u64 = 256 << 20;

/// A path as the tools see it: where it is, canonical, and its resource
/// name, which is that path.
struct Place {
    path: PathBuf,
    name: String,
}

impl Inner {
    /// Run `call` (the running call as its caller wrote it) in `root`.
    pub(crate) fn execute(
        &self,
        root: &Path,
        running: &Running<'_>,
        call: &Call,
        report: &mut Report,
    ) -> Ran {
        let (id, input) = (running.id, running.input);
        if call.tool == "bash" {
            return (parse(input).and_then(|i| self.bash(root, running, i, report)))
                .unwrap_or_else(|message| report.failed(&message).into());
        }
        let result = match call.tool.as_str() {
            "read" if program(&running.call.caller) => {
                parse(input).and_then(|i| self.give(root, i, report))
            }
            "read" => parse(input).and_then(|i| self.read(root, i, report)),
            "write" => parse(input).and_then(|i| self.write(root, id, i, call, report)),
            "edit" => parse(input).and_then(|i| self.edit(root, id, i, call, report)),
            other => Err(format!("the workspace has no tool `{other}`")),
        };
        result
            .unwrap_or_else(|message| report.failed(&message))
            .into()
    }

    fn bash(
        &self,
        root: &Path,
        running: &Running<'_>,
        input: Bash,
        report: &mut Report,
    ) -> Result<Ran, String> {
        let call = running.id;
        let name = self.voice.name(call);
        // A time limit is for whoever waits on the result, and nobody waits
        // on a background call: it has none unless it sets one.
        let limit = match running.call.caller {
            Caller::Background { .. } => None,
            Caller::Program { .. } => Some(PROGRAMS_LIMIT),
            _ => Some(AGENTS_LIMIT),
        };
        let timeout = (input.timeout_ms).or(limit).map(Duration::from_millis);
        let truncator = Truncator::new(pattern(input.grep.as_deref())?);
        // Without this record, an instance killed now would leave the tree
        // running with nobody to end it.
        self.marks
            .running(call, &name)
            .map_err(|e| format!("cannot record the command: {e}"))?;
        let scope = self.scope(call, &running.call.caller);
        // A program sees a failure by its throw alone, and agents write
        // `check | tail -30` in one, whose exit code is `tail`'s.
        let line = match program(&running.call.caller) {
            true => format!("set -o pipefail; {}", input.command),
            false => input.command,
        };
        let command = shell::start(
            &name,
            &line,
            root,
            &scope,
            timeout,
            running.cancel,
            truncator,
        )
        .map_err(|e| format!("cannot run the command: {e}"))?;
        self.follow(running, command, report)
    }

    /// Run on a `bash` call that moved from an earlier image of the limb,
    /// from what its command carried and its descriptors.
    pub(crate) fn resume_bash(
        &self,
        running: &Running<'_>,
        carried: &str,
        fds: Vec<OwnedFd>,
        report: &mut Report,
    ) -> Result<Ran, String> {
        let input: Bash = parse(running.input)?;
        let pattern = pattern(input.grep.as_deref())?;
        let command = shell::resume(carried, fds, pattern)?;
        self.follow(running, command, report)
    }

    /// Follow a command to its end, or to its move.
    fn follow(
        &self,
        running: &Running<'_>,
        command: shell::Command,
        report: &mut Report,
    ) -> Result<Ran, String> {
        let call = running.id;
        let progress = |chunk| self.voice.live(Live::Call { call, chunk });
        let watched = shell::watch(
            command,
            running.limit,
            running.cancel,
            running.moving,
            |output| self.outlives(running, output),
            progress,
        )
        .map_err(|e| format!("cannot run the command: {e}"))?;
        let ran = match watched {
            Watched::Ran(ran) => ran,
            Watched::Moved(carried, fds) => {
                let state = serde_json::to_string(&carried)
                    .map_err(|e| format!("what the command carries: {e}"))?;
                return Ok(Ran::Moved { state, fds });
            }
        };
        // What outlived SIGKILL stays recorded, for the next instance.
        if ran.tree.survivors.is_empty() {
            self.marks.ran(call);
        }
        let ended = shell::describe(&ran, running.shutting_down());
        let output = if program(&running.call.caller) {
            let whole = (ran.output.whole.as_deref()).map(String::from_utf8_lossy);
            let code = match &ran.ended {
                Ended::Exited(status) if enough(*status) => Some(0),
                Ended::Exited(status) => status.code(),
                Ended::TimedOut(_) | Ended::Stopped => None,
            };
            let value = serde_json::json!({
                "output": whole.as_deref().unwrap_or(&ran.output.text),
                "exitCode": code,
            });
            Output {
                model: report.text(&format!("{}{ended}", ran.output.text)),
                full: None,
                value: Some(report.value(value.to_string().into_bytes())),
                observes: Vec::new(),
            }
        } else {
            let (view, full) = self.shown(call, ran.output, &ended, report);
            Output {
                model: report.text(&view),
                full,
                value: None,
                observes: Vec::new(),
            }
        };
        Ok(match ran.ended {
            Ended::Exited(status)
                if status.success() || (program(&running.call.caller) && enough(status)) =>
            {
                Outcome::Completed(output)
            }
            Ended::Exited(_) | Ended::TimedOut(_) => Outcome::Failed(output),
            Ended::Stopped => Outcome::Interrupted {
                partial: Some(output),
            },
        }
        .into())
    }

    /// Whether a command runs on past its time limit: an agent waits on it,
    /// so the brain moves it to the background on hearing what it has
    /// printed so far, and the agent decides. A program has nobody to
    /// decide, and an agent that gave a limit to its background work, or
    /// Max, meant it to stop.
    fn outlives(&self, running: &Running<'_>, output: &Truncator) -> bool {
        if !matches!(running.call.caller, Caller::Agent { .. }) {
            return false;
        }
        // The whole of it goes to a file, not into the records.
        let mut whole = Report::new(None);
        let (view, _) = self.shown(running.id, output.clone().finish(), "", &mut whole);
        let view = Bytes::from(view);
        self.voice.say(Batch {
            facts: vec![Fact::Change(Change {
                resource: self.key(crate::OUTPUT, &running.id.to_string()),
                version: Version::Is(Digest::of(&view.0)),
                by: None,
                content: Some(view.id()),
                wakes: false,
            })],
            values: vec![view],
        });
        true
    }

    fn read(&self, root: &Path, input: Read, report: &mut Report) -> Result<Outcome, String> {
        let place = place(root, &input.path);
        let shown = &place.name;
        if place.path.is_dir() {
            let names = names(&place.path).map_err(|e| format!("cannot list {shown}: {e}"))?;
            let said = match names.is_empty() {
                true => "(empty directory)".into(),
                false => budgeted(names.iter().map(String::as_str), 1, false),
            };
            return Ok(report.completed(&said, Vec::new()));
        }
        let bytes = contents(&place.path).map_err(|e| format!("cannot read {shown}: {e}"))?;
        let observes = self.observations(&place.name, Version::Is(Digest::of(&bytes)));
        if harness_picture::is(&bytes) {
            let blocks = picture(bytes).map_err(|why| format!("cannot show {shown}: {why}"))?;
            return Ok(Outcome::Completed(Output {
                model: report.value(blocks.to_string().into_bytes()),
                full: None,
                value: None,
                observes,
            }));
        }
        if harness_pdf::is(&bytes) {
            let pages = pdf(shown, &bytes, &input, false)?;
            let blocks = serde_json::json!(pages.model);
            return Ok(Outcome::Completed(Output {
                model: report.value(blocks.to_string().into_bytes()),
                full: None,
                value: None,
                observes,
            }));
        }
        if bytes.is_empty() {
            return Ok(report.completed("(empty file)", observes));
        }
        if bytes[..bytes.len().min(8192)].contains(&0) {
            let said = format!("(a binary file of {} bytes, not shown)", bytes.len());
            return Ok(report.completed(&said, observes));
        }
        let content = String::from_utf8_lossy(&bytes);
        let offset = input.offset.unwrap_or(1).max(1);
        let lines = content
            .lines()
            .skip(offset - 1)
            .take(input.limit.unwrap_or(usize::MAX));
        let mut said = budgeted(lines, offset, true);
        if said.is_empty() {
            let has = self::lines(content.lines().count());
            said = format!("(no lines there: the file has {has})");
        }
        Ok(report.completed(&said, observes))
    }

    /// What a program is given by `read`: a file's text as it is, or a
    /// directory's names.
    fn give(&self, root: &Path, input: Read, report: &mut Report) -> Result<Outcome, String> {
        let place = place(root, &input.path);
        let shown = &place.name;
        let (value, said, observes) = if place.path.is_dir() {
            let names = names(&place.path).map_err(|e| format!("cannot list {shown}: {e}"))?;
            let said = format!("({} names, given to its program)", names.len());
            (serde_json::json!(names), said, Vec::new())
        } else {
            let bytes = contents(&place.path).map_err(|e| format!("cannot read {shown}: {e}"))?;
            let version = Version::Is(Digest::of(&bytes));
            if harness_pdf::is(&bytes) {
                let pages = pdf(shown, &bytes, &input, true)?;
                let words = serde_json::json!(pages.words);
                return Ok(Outcome::Completed(Output {
                    model: report.value(serde_json::json!(pages.model).to_string().into_bytes()),
                    full: None,
                    value: Some(report.value(words.to_string().into_bytes())),
                    observes: self.observations(&place.name, version),
                }));
            }
            let text = String::from_utf8(bytes)
                .map_err(|_| format!("{shown} is not text: a program is given only text"))?;
            let given: Vec<&str> = (text.split_inclusive('\n'))
                .skip(input.offset.unwrap_or(1).max(1) - 1)
                .take(input.limit.unwrap_or(usize::MAX))
                .collect();
            let said = format!("({}, given to its program)", lines(given.len()));
            let observes = self.observations(&place.name, version);
            (serde_json::json!(given.concat()), said, observes)
        };
        Ok(Outcome::Completed(Output {
            model: report.text(&said),
            full: None,
            value: Some(report.value(value.to_string().into_bytes())),
            observes,
        }))
    }

    fn write(
        &self,
        root: &Path,
        id: CallId,
        input: Write,
        call: &Call,
        report: &mut Report,
    ) -> Result<Outcome, String> {
        let place = place(root, &input.path);
        let path = &input.path;
        let _files = lock(&self.files);
        let before = match contents(&place.path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("cannot read {path}: {e}")),
        };
        let current = before
            .as_deref()
            .map_or(Version::Gone, |b| Version::Is(Digest::of(b)));
        let target = Version::Is(Digest::of(input.content.as_bytes()));
        if current == target {
            // Writing what is already there changes nothing, so a rerun of a
            // write that landed completes rather than being refused.
            let said = format!("{SAME}: {path} is as it was.");
            return Ok(report.completed(&said, self.observations(&place.name, target)));
        }
        let seen = self.seen(&place, call, current);
        if seen == Some(false) {
            return Ok(self.refuse(root, id, &place, current, call, report));
        }
        let new_to_it = seen.is_none() && !self.made_by(&call.caller, &place.path);
        if let Some(parent) = place.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        replace(&place.path, input.content.as_bytes())
            .map_err(|e| format!("cannot write {}: {e}", input.path))?;
        self.changed(report, &place.name, target, id);
        let new = &input.content;
        let made = |old: &str| changed(old, new).unwrap_or_else(|| "it is empty".into());
        let (what, was) = match before.as_deref().map(std::str::from_utf8) {
            None => (format!("a new file: {}", made("")), None),
            Some(Ok(old)) => (made(old), Some(lines(old.lines().count()))),
            Some(Err(_)) => (
                format!("{}, over what was not text", made("")),
                before.as_ref().map(|b| format!("{} bytes", b.len())),
            ),
        };
        // Over a file the caller never saw, a collision shows at once.
        let said = match was {
            None => format!("Wrote {path}, {what}."),
            Some(was) if new_to_it => {
                format!("Wrote {path}: {what}. You had not seen what was there ({was}).")
            }
            Some(_) => format!("Wrote {path}: {what}."),
        };
        Ok(report.completed(&said, self.observations(&place.name, target)))
    }

    /// Apply the replacements in order, each to the text the ones before it
    /// left, and write the result once: all of them or nothing. Each `old`
    /// is the check that the text it replaces is as the caller expects, so
    /// what the caller has seen of the file does not matter. One that does
    /// not match exactly once (or at all, with `all`) fails the edit, naming
    /// it and showing the file, which the caller has then seen. One that
    /// lands has shown its caller the file only if the caller's view was
    /// current, so only then does the caller see the version it made: a
    /// later write on a stale view is still refused.
    fn edit(
        &self,
        root: &Path,
        id: CallId,
        input: Edit,
        call: &Call,
        report: &mut Report,
    ) -> Result<Outcome, String> {
        let place = place(root, &input.path);
        let path = &input.path;
        let _files = lock(&self.files);
        if input.edits.is_empty() {
            return Err("`edits` is empty: give at least one replacement".into());
        }
        let bytes =
            contents(&place.path).map_err(|e| format!("cannot read {}: {e}", place.name))?;
        let current = Version::Is(Digest::of(&bytes));
        let content = String::from_utf8(bytes).map_err(|_| format!("{path} is not UTF-8 text"))?;
        let mut edited = content.clone();
        let mut count = 0;
        for (n, r) in input.edits.iter().enumerate() {
            let found = edited.matches(&r.old).count();
            let wrong = match found {
                _ if r.old.is_empty() => {
                    Some("is empty; use `write` to replace a whole file".into())
                }
                0 => Some("does not occur".into()),
                1 => None,
                _ if r.all => None,
                n => Some(format!(
                    "occurs {n} times; include more context to pick one, or set `all`"
                )),
            };
            if let Some(wrong) = wrong {
                let wrong = match input.edits.len() {
                    1 => format!("`old` {wrong}"),
                    total => format!(
                        "the `old` of replacement {} of {total} {wrong}, in the text the ones before it left",
                        n + 1
                    ),
                };
                let from = start(&content, &r.old).unwrap_or(1);
                let shown = budgeted(content.lines().skip(from - 1), from, true);
                let said = format!(
                    "Nothing written to {path}: {wrong}. It is as it was, which counts as having read it:\n{shown}"
                );
                return Ok(Outcome::Failed(
                    report.output(&said, self.observations(&place.name, current)),
                ));
            }
            edited = match r.all {
                true => edited.replace(&r.old, &r.new),
                false => edited.replacen(&r.old, &r.new, 1),
            };
            count += found;
        }
        let seen = self.seen(&place, call, current);
        let knew = seen.unwrap_or_else(|| self.made_by(&call.caller, &place.path));
        replace(&place.path, edited.as_bytes()).map_err(|e| format!("cannot write {path}: {e}"))?;
        let version = Version::Is(Digest::of(edited.as_bytes()));
        self.changed(report, &place.name, version, id);
        let s = if count == 1 { "" } else { "s" };
        let said = format!("Replaced {count} occurrence{s} in {path}.");
        if knew {
            return Ok(report.completed(&said, self.observations(&place.name, version)));
        }
        let said = match seen {
            Some(_) => format!("{said} The rest of it changed since you last saw it."),
            None => said,
        };
        Ok(report.completed(&said, Vec::new()))
    }

    /// The view of an output, and the whole of it when the view left some
    /// out: kept as a file the agent can `read` or search, which the view
    /// names, and, as much as a record holds, as a value. Both close with how
    /// it `ended`.
    fn shown(
        &self,
        call: CallId,
        output: Truncated,
        ended: &str,
        report: &mut Report,
    ) -> (String, Option<ValueId>) {
        let Some(whole) = output.whole else {
            return (output.text + ended, None);
        };
        let kept = self.outputs.keep(call, &whole);
        let said = match kept {
            Ok(path) => format!(
                "[cut to fit; the whole output is in {}, to `read` or to search with `bash`. A file you want whole, `read` itself]\n",
                path.display()
            ),
            Err(e) => format!("[cut to fit; the whole output could not be kept: {e}]\n"),
        };
        let mut whole = recorded(whole);
        if !whole.ends_with(b"\n") {
            whole.push(b'\n');
        }
        whole.extend_from_slice(ended.as_bytes());
        (output.text + &said + ended, Some(report.value(whole)))
    }

    /// Whether `call`'s caller, if it has seen the file at `place`, last saw
    /// it as it is now: named as its context saw it, which may have been by
    /// another path to the same file.
    fn seen(&self, place: &Place, call: &Call, current: Version) -> Option<bool> {
        let key = self.key(crate::FILE, &place.name);
        call.expects
            .iter()
            .find(|o| {
                o.resource.kind() == key.kind()
                    && o.resource.limb() == key.limb()
                    && o.resource.name().starts_with('/')
                    && canonical(Path::new(&o.resource.name())) == place.path
            })
            .map(|o| o.version == current && !self.unseen(&call.caller, o))
    }

    /// The refusal of a write whose caller saw the file before it changed
    /// to `current`. It shows the file as `read` would, so the caller has
    /// seen it once the refusal reaches it.
    fn refuse(
        &self,
        root: &Path,
        id: CallId,
        place: &Place,
        current: Version,
        call: &Call,
        report: &mut Report,
    ) -> Outcome {
        let shown = match current {
            Version::Gone => Some(report.output(
                "(it does not exist now)",
                self.observations(&place.name, Version::Gone),
            )),
            Version::Is(_) => self.look(root, place, report),
        };
        let shown = shown.map(
            |shown| match self.shown_before(id, &call.caller, &shown.observes) {
                true => report.output(
                    "(as shown with the earlier refusal of this response)",
                    shown.observes,
                ),
                false => shown,
            },
        );
        Outcome::Refused {
            current: vec![Observation {
                resource: self.key(crate::FILE, &place.name),
                version: current,
            }],
            shown,
        }
    }

    /// What `read` returns of a file.
    fn look(&self, root: &Path, place: &Place, report: &mut Report) -> Option<Output> {
        let read = Read {
            path: place.path.to_string_lossy().into_owned(),
            offset: None,
            limit: None,
        };
        match self.read(root, read, report) {
            Ok(Outcome::Completed(output)) => Some(output),
            _ => None,
        }
    }

    pub(crate) fn observations(&self, name: &str, version: Version) -> Vec<Observation> {
        self.keys(name)
            .into_iter()
            .map(|resource| Observation { resource, version })
            .collect()
    }
}

/// The flag that makes a limb's executable the process that reads one PDF
/// ([`read_pdf`]).
pub const PDF: &str = "--pdf";

/// The pages `input` asks for of the PDF `bytes`, which is at `path`.
fn pdf(path: &str, bytes: &[u8], input: &Read, program: bool) -> Result<Pages, String> {
    let part = Part {
        offset: input.offset,
        limit: input.limit,
        program,
    };
    let part = serde_json::to_string(&part).map_err(|e| format!("cannot read {path}: {e}"))?;
    let mut reader =
        harness_confined::command(PDF).map_err(|e| format!("cannot read {path}: {e}"))?;
    reader.arg(part);
    harness_confined::ask(reader, bytes).map_err(|why| format!("cannot read {path}: {why}"))
}

/// What that process does with its input, a PDF: read the `part` of it, and
/// return what to print.
pub fn read_pdf(part: &str) -> String {
    harness_confined::answer(|| {
        let part = serde_json::from_str(part).map_err(|e| format!("the part asked for: {e}"))?;
        let mut bytes = Vec::new();
        (io::stdin().lock().take(harness_pdf::BYTES as u64 + 1))
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        harness_pdf::read(bytes, part)
    })
}

/// What is in a directory, sorted, each directory's name ending in `/`.
fn names(dir: &Path) -> io::Result<Vec<String>> {
    let mut names: Vec<String> = fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            match e.file_type().is_ok_and(|t| t.is_dir()) {
                true => name + "/",
                false => name,
            }
        })
        .collect();
    names.sort();
    Ok(names)
}

/// Whether a pipe ended because its reader had enough, as `head` does
/// (SIGPIPE's exit code), which only `pipefail` counts as a failure.
fn enough(status: ExitStatus) -> bool {
    status.code() == Some(128 + libc::SIGPIPE)
}

/// Whether a program made the call, so its result is data for that.
fn program(caller: &Caller) -> bool {
    matches!(caller, Caller::Program { .. })
}

/// `path` as the tools see it, relative to `root` unless absolute or `~/…`.
fn place(root: &Path, path: &str) -> Place {
    let path = canonical(&absolute(Path::new(path)).unwrap_or_else(|_| root.join(path)));
    Place {
        name: path.to_string_lossy().into_owned(),
        path,
    }
}

/// What is in the file at `path`. Only a file: a pipe with no writer never
/// opens, and a device may never end. And not a database in use, which has a
/// `-shm` beside it: this process may be the one that uses it, as its limb's
/// own, and closing either file would drop every lock SQLite holds on it here
/// (fcntl(2)), so that another process's writes could damage it.
fn contents(path: &Path) -> io::Result<Vec<u8>> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() {
        return Err(io::Error::other("it is not a file"));
    }
    let mut beside = path.as_os_str().to_owned();
    beside.push("-shm");
    if path.as_os_str().as_encoded_bytes().ends_with(b"-shm") || Path::new(&beside).exists() {
        let why = "it is an SQLite database in use, which only SQLite can open safely: query it from `bash`";
        return Err(io::Error::other(why));
    }
    if meta.len() > FILE_LIMIT {
        let (is, most) = (meta.len() >> 20, FILE_LIMIT >> 20);
        let why = format!("it is {is} MiB, and a file is taken only up to {most} MiB");
        return Err(io::Error::other(why));
    }
    fs::read(path)
}

/// A file's version on disk.
pub(crate) fn version(path: &Path) -> io::Result<Version> {
    match contents(path) {
        Ok(bytes) => Ok(Version::Is(Digest::of(&bytes))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Version::Gone),
        Err(e) => Err(e),
    }
}

fn parse<T: DeserializeOwned>(input: &[u8]) -> Result<T, String> {
    serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))
}

fn pattern(grep: Option<&str>) -> Result<Option<Regex>, String> {
    match grep {
        None | Some("") => Ok(None),
        Some(p) => Regex::new(p)
            .map(Some)
            .map_err(|e| format!("invalid grep pattern: {e}")),
    }
}

/// The line to show `content` from so that `near`, or failing that its
/// first line, is in view: from a little before it, when the whole of
/// `content` would not fit in [`READ_BUDGET`].
fn start(content: &str, near: &str) -> Option<usize> {
    if content.len() <= READ_BUDGET {
        return None;
    }
    let at = content
        .find(near)
        .or_else(|| content.find(near.lines().find(|l| !l.trim().is_empty())?.trim()))?;
    Some(content[..at].lines().count().saturating_sub(LEAD).max(1))
}

/// `lines` from line `first` on, whole, until [`READ_BUDGET`]; then where
/// to read on. A single line longer than the budget is shown up to it, and
/// says how much of it is left out.
fn budgeted<'a>(lines: impl Iterator<Item = &'a str>, first: usize, numbered: bool) -> String {
    let mut text = String::new();
    let mut lines = (first..).zip(lines).peekable();
    while let Some((n, line)) = lines.next() {
        let number = if numbered {
            format!("{n:>6}\t")
        } else {
            String::new()
        };
        if text.len() + number.len() + line.len() + 1 > READ_BUDGET {
            if text.is_empty() {
                let end = (0..=READ_BUDGET - number.len())
                    .rev()
                    .find(|&i| line.is_char_boundary(i))
                    .unwrap_or(0);
                return format!(
                    "{number}{}\n[line {n} goes on for {} more bytes than a read returns ({} KiB){}]",
                    &line[..end],
                    line.len() - end,
                    READ_BUDGET / 1024,
                    match lines.peek() {
                        Some((next, _)) => format!("; read on with offset {next}"),
                        None => "; it is the last".into(),
                    }
                );
            }
            let on = if numbered {
                format!("; read on with offset {n}")
            } else {
                String::new()
            };
            return format!(
                "{text}[stopped before line {n}: a read returns at most {} KiB{on}]",
                READ_BUDGET / 1024
            );
        }
        text.push_str(&number);
        text.push_str(line);
        text.push('\n');
    }
    text
}

/// The image `bytes` are, as content blocks for a model: itself, and its
/// size where it is seen smaller than it is. It is recorded as it was unless
/// that is too large, since Max can be shown it too.
fn picture(bytes: Vec<u8>) -> Result<serde_json::Value, String> {
    let fitted = harness_picture::fitted(&bytes)?;
    let bytes = match fitted.smaller {
        Some(smaller) if bytes.len() > harness_picture::MAX_BYTES => smaller,
        _ => bytes,
    };
    let mut blocks = vec![serde_json::json!({
        "type": "image",
        "source": {
            "type": "base64",
            "media_type": fitted.media_type,
            "data": STANDARD.encode(bytes),
        },
    })];
    let (was, seen) = (fitted.was, fitted.seen);
    if was != seen {
        let said = format!(
            "[{} × {} pixels, shown to you at {} × {}: to see part of it at full size, crop it, as with `uv run -q --no-project --with pillow python`, and `read` that]",
            was.0, was.1, seen.0, seen.1
        );
        blocks.insert(0, serde_json::json!({ "type": "text", "text": said }));
    }
    Ok(blocks.into())
}
