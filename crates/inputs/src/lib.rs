//! The digest of everything some of the workspace's packages are compiled
//! from, for a build script to key what they make by: the brain's fold id
//! (`harness_core::build::FoldId`) is the digest of `harness-core` and
//! `harness-store`.
//!
//! It reads what cargo resolves (`cargo metadata`) rather than a list kept
//! by hand, so a new dependency or feature enters it with nothing to keep
//! up, and it over-approximates: a comment edit in one of the packages
//! makes a new digest. Into it go:
//!
//! - each package in the packages' closure of normal and build
//!   dependencies, for the target being built: a path package's every file
//!   under its directory, by its path from the workspace root; another by
//!   its id (name, version and source, whose checksum `Cargo.lock` holds);
//!   and for each, the features cargo unifies onto it across the workspace;
//! - the workspace's `Cargo.toml` (edition, profiles), `Cargo.lock`,
//!   `rust-toolchain.toml` and `.cargo/config.toml`;
//! - the target, profile, opt-level, debug setting, C flags and rustflags
//!   of the build running the script, and the compiler's `rustc -vV`;
//! - this file, and the names asked for.
//!
//! A path package that could compile in what none of those hold is refused:
//! one whose source reads a file or variable as it compiles ([`READS`]),
//! with a build script, or with a target outside its directory.
//!
//! It can't see which of the workspace's packages are built with the ones
//! named, and so which of the features unified onto a dependency are really
//! on: a caller for whom that matters adds it from the compiled code, as the
//! brain's `own_fold` does.
//!
//! No absolute path goes in, so two clones of one commit agree.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

/// The macros that compile in more than a package's own files; `env` also
/// ends `option_env`'s name.
const READS: [&str; 4] = ["include", "include_str", "include_bytes", "env"];

/// The digest, as 64 lowercase hex digits, of what the workspace packages
/// named `packages` are compiled from (the crate docs say what), for the
/// build script calling it. It prints the `cargo::rerun-if-changed` lines
/// that run the script again when one of those files changes.
pub fn digest(packages: &[&str]) -> Result<String, String> {
    let var = |name: &str| {
        env::var(name).map_err(|_| format!("cargo sets no {name}: not run from a build script"))
    };
    let manifest = var("CARGO_MANIFEST_DIR")?;
    let target = var("TARGET")?;
    let metadata = run(Command::new(var("CARGO")?)
        .args([
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--filter-platform",
            &target,
        ])
        .current_dir(&manifest))?;
    let metadata: Value = serde_json::from_slice(&metadata)
        .map_err(|e| format!("`cargo metadata` printed what isn't JSON: {e}"))?;
    let root = PathBuf::from(text(&metadata["workspace_root"])?);

    let mut hasher = blake3::Hasher::new();
    let mut put = |bytes: &[u8]| {
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    };
    put(include_bytes!("lib.rs"));
    for package in packages {
        put(package.as_bytes());
    }
    for name in [
        "TARGET",
        "PROFILE",
        "OPT_LEVEL",
        "DEBUG",
        "CARGO_ENCODED_RUSTFLAGS",
        "CFLAGS",
        "LIBSQLITE3_FLAGS",
    ] {
        put(env::var(name).unwrap_or_default().as_bytes());
        println!("cargo::rerun-if-env-changed={name}");
    }
    put(&run(Command::new(var("RUSTC")?).arg("-vV"))?);
    for file in [
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        ".cargo/config.toml",
    ] {
        put(file.as_bytes());
        let path = root.join(file);
        match fs::read(&path) {
            Ok(bytes) => {
                put(&bytes);
                println!("cargo::rerun-if-changed={}", path.display());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => put(b"absent"),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    for (key, (dir, features)) in closure(&metadata, &root, packages)? {
        put(key.as_bytes());
        put(&features.len().to_le_bytes());
        for feature in features {
            put(feature.as_bytes());
        }
        if let Some(dir) = dir {
            let files = files(&dir)?;
            put(&files.len().to_le_bytes());
            for (relative, bytes) in files {
                if relative.ends_with(".rs")
                    && let Some(read) = reads(&String::from_utf8_lossy(&bytes))
                {
                    return Err(format!(
                        "{key}/{relative} has `{read}`, which can compile in what this digest does not hold"
                    ));
                }
                put(relative.as_bytes());
                put(&bytes);
            }
            println!("cargo::rerun-if-changed={}", dir.display());
        }
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// What in `source` can compile in more than a package's own files: one of
/// [`READS`] called, with any brackets, or a module's `path` attribute. It
/// matches text, so it finds one in a comment or a string too, and a `path`
/// set to a string anywhere.
fn reads(source: &str) -> Option<String> {
    let after = |word: &str, mark: char, then: fn(&str) -> bool| {
        source.match_indices(word).any(|(at, _)| {
            let rest = source[at + word.len()..].trim_start();
            rest.strip_prefix(mark)
                .is_some_and(|rest| then(rest.trim_start()))
        })
    };
    let called = READS.iter().find(|name| after(name, '!', |_| true));
    let path = || {
        after("path", '=', |to| {
            ["\"", "r\"", "r#"].iter().any(|s| to.starts_with(s))
        })
    };
    called
        .map(|name| format!("{name}!"))
        .or_else(|| path().then(|| "path = \"..\"".to_owned()))
}

/// Each package some are compiled from, by its key (a path package's
/// directory from the workspace root, another's id), with a path package's
/// directory and the features cargo resolved for it.
type Closure = BTreeMap<String, (Option<PathBuf>, BTreeSet<String>)>;

/// The [`Closure`] of `packages`, in the workspace at `root`.
fn closure(metadata: &Value, root: &Path, packages: &[&str]) -> Result<Closure, String> {
    let nodes: BTreeMap<&str, &Value> = (array(&metadata["resolve"]["nodes"])?.iter())
        .map(|n| Ok((text(&n["id"])?, n)))
        .collect::<Result<_, String>>()?;
    let all = array(&metadata["packages"])?;
    let mut todo = Vec::new();
    for name in packages {
        let found = all
            .iter()
            .find(|p| p["name"] == *name && p["source"].is_null());
        let found = found.ok_or_else(|| format!("the workspace has no package {name}"))?;
        todo.push(text(&found["id"])?);
    }
    let mut seen = BTreeSet::new();
    let mut closure = BTreeMap::new();
    while let Some(id) = todo.pop() {
        if !seen.insert(id) {
            continue;
        }
        let node = nodes
            .get(id)
            .ok_or_else(|| format!("`cargo metadata` resolved no {id}"))?;
        let package = (all.iter().find(|p| p["id"] == id))
            .ok_or_else(|| format!("`cargo metadata` describes no {id}"))?;
        let (key, dir) = if package["source"].is_null() {
            let dir = Path::new(text(&package["manifest_path"])?)
                .parent()
                .ok_or_else(|| format!("{id}'s manifest is in no directory"))?
                .to_owned();
            let relative = dir
                .strip_prefix(root)
                .map_err(|_| format!("{id} is outside the workspace at {}", root.display()))?;
            for target in array(&package["targets"])? {
                let at = text(&target["src_path"])?;
                if array(&target["kind"])?.iter().any(|k| k == "custom-build")
                    || !Path::new(at).starts_with(&dir)
                {
                    return Err(format!(
                        "{id} is built from {at}, which can take in what this digest does not hold"
                    ));
                }
            }
            (relative.display().to_string(), Some(dir))
        } else {
            (id.to_owned(), None)
        };
        let features = (array(&node["features"])?.iter())
            .map(|f| text(f).map(str::to_owned))
            .collect::<Result<_, _>>()?;
        closure.insert(key, (dir, features));
        for dep in array(&node["deps"])? {
            let compiled = (array(&dep["dep_kinds"])?.iter())
                .any(|k| k["kind"].is_null() || k["kind"] == "build");
            if compiled {
                todo.push(text(&dep["pkg"])?);
            }
        }
    }
    Ok(closure)
}

/// Every file under `dir`, by its path from `dir`, in order.
fn files(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut files = BTreeMap::new();
    let mut todo = vec![dir.to_owned()];
    while let Some(at) = todo.pop() {
        let entries = fs::read_dir(&at).map_err(|e| format!("{}: {e}", at.display()))?;
        for entry in entries {
            let path = entry.map_err(|e| format!("{}: {e}", at.display()))?.path();
            if path.is_dir() {
                todo.push(path);
            } else {
                let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let relative = path.strip_prefix(dir).unwrap_or(&path);
                files.insert(relative.display().to_string(), bytes);
            }
        }
    }
    Ok(files)
}

/// What `command` prints, if it succeeds.
fn run(command: &mut Command) -> Result<Vec<u8>, String> {
    let shown = format!("{command:?}");
    let out = command.output().map_err(|e| format!("{shown}: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "{shown} failed ({}): {}",
            out.status,
            stderr.trim()
        ));
    }
    Ok(out.stdout)
}

fn text(value: &Value) -> Result<&str, String> {
    value
        .as_str()
        .ok_or_else(|| format!("`cargo metadata` printed {value} where a string goes"))
}

fn array(value: &Value) -> Result<&Vec<Value>, String> {
    value
        .as_array()
        .ok_or_else(|| format!("`cargo metadata` printed {value} where a list goes"))
}
