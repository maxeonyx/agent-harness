//! The harness's own commands, in a directory first on the `PATH` of every
//! command an agent runs: `nice` ([`crate::nice`]), and `secret-name`, which
//! is how an agent points `redact` at a secret that is in a file or a
//! variable without writing it.

use std::ffi::OsString;
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::ExitCode;
use std::sync::OnceLock;
use std::{env, fs};

use harness_core::redaction::{self, Print};

/// The command, and what `harness-limb` runs it by.
pub const SECRET_NAME: &str = "secret-name";

/// The `PATH` with the directory on it.
static PATH: OnceLock<OsString> = OnceLock::new();

/// Put the commands in `dir`, for the commands started from here on.
pub fn open(dir: &Path) {
    if PATH.get().is_some() {
        return;
    }
    if let Err(e) = crate::nice::open(dir) {
        errln!("agents' `nice` gives way only to their own work: {e}");
    }
    let named = env::current_exe().and_then(|limb| {
        let limb = quoted(&limb)?;
        write(
            dir,
            SECRET_NAME,
            &format!("#!/bin/sh\nexec {limb} {SECRET_NAME} \"$@\"\n"),
        )
    });
    if let Err(e) = named {
        errln!("agents have no `{SECRET_NAME}`: {e}");
    }
    let path = env::var_os("PATH").unwrap_or_default();
    let dirs = [dir.to_path_buf()];
    match env::join_paths(dirs.into_iter().chain(env::split_paths(&path))) {
        Ok(path) => drop(PATH.set(path)),
        Err(e) => errln!("agents have none of the harness's own commands: {e}"),
    }
}

/// The `PATH` a command finds them on.
pub fn path() -> Option<&'static OsString> {
    PATH.get()
}

/// Write the command `name` in `dir`.
pub(crate) fn write(dir: &Path, name: &str, script: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let written = dir.join(format!("{name}.new"));
    fs::write(&written, script)?;
    fs::set_permissions(&written, fs::Permissions::from_mode(0o755))?;
    fs::rename(&written, dir.join(name))
}

/// `path` as a word of a shell script.
pub(crate) fn quoted(path: &Path) -> io::Result<String> {
    (path.to_str().filter(|path| !path.contains('\'')))
        .map(|path| format!("'{path}'"))
        .ok_or_else(|| io::Error::other(format!("{} can't be named in a script", path.display())))
}

/// `secret-name`: print the name `redact` takes for the secret on the
/// standard input.
pub fn secret_name(args: &[&str]) -> ExitCode {
    let mut secret = Vec::new();
    let read = io::stdin().read_to_end(&mut secret);
    let secret = String::from_utf8_lossy(&secret);
    let (texts, left) = Print::of(&secret);
    let why = match read {
        _ if !args.is_empty() => {
            "give it the secret on its standard input, as in `secret-name < token.txt`: anybody can \
             read an argument"
                .into()
        }
        Err(e) => format!("its standard input: {e}"),
        Ok(0) => "nothing is on its standard input".into(),
        Ok(_) if texts.is_empty() => format!(
            "that can't be looked for by itself: it has no {} characters in a row that are \
             printable ASCII, neither a quote nor a backslash, and not only digits",
            Print::SHORTEST
        ),
        Ok(_) => {
            if left > 0 {
                errln!(
                    "{SECRET_NAME}: {left} characters of it are in pieces too short to look for, \
                     and would stay"
                );
            }
            println!("{}", redaction::name(&texts));
            return ExitCode::SUCCESS;
        }
    };
    errln!("{SECRET_NAME}: {why}");
    ExitCode::FAILURE
}
