//! The tools of the workspace and its shell, as a context's root declares
//! them, and the instructions that come with each: what one says names
//! only its own tools, since an agent may hold the files with no shell.

use std::path::Path;

use harness_core::call::BACKGROUND_SAYS;
use harness_core::limb::{Audience, Branch, TEXT, Tool};
use serde_json::json;

/// Where an agent works, rendered into every root of an agent there: a
/// working directory's own instructions; for a clone made for its agent,
/// that it is its own.
pub fn instructions(root: &Path, branch: Option<&Branch>) -> String {
    let own = match branch {
        Some(Branch { from, name, base }) => format!(
            " This directory is your own clone of `{from}`, on the branch `{name}`, made from `{base}`. \
Nobody else works in it. Commit your work here and push it: `git push -u origin {name}`."
        ),
        None => String::new(),
    };
    format!(
        "You work in the directory `{}`. Relative paths are relative to it.{own}",
        root.display()
    )
}

/// How to use the file tools, wherever an agent works.
pub const FILES: &str = "\
Your calls to this workspace run one after another, in the order you write them, each once the one before has ended.

`read` returns whole numbered lines, as many as you ask for up to 64 KiB, and says where to read on; it shows an image as an image, and a PDF as its pages. \
In a program, `read` gives a file's whole text, however long, so a program can search files and return only the lines you need.

This directory is shared: forks of your context and other agents may work in it too. \
When a file you have read changes, you are told at your next turn. \
An `edit` lands whenever each `old` matches, since that is the text it changes. \
A `write` is refused, with no effect, if the file has changed since you last saw it through `read`, `write` or `edit`, unless your own calls changed it; \
the refusal shows the file as it is now, which counts as reading it. \
To change several places in a file, give one `edit` several replacements: they land together or not at all.

`AGENTS.md` files below this directory apply to the work inside their own directory: read one before working there.";

/// How to use the shell.
pub const SHELL: &str = "\
Every `bash` call starts a fresh shell in your directory: no working directory, variables or background jobs carry over. \
Each command owns every process it starts, `setsid` or not, and they are all stopped when it ends or is stopped. \
To keep a server running across calls, run its command in the background, if you can: it runs until that call is stopped. \
Stop a process by its PID (`kill <pid>`) rather than by name with `pkill`, and keep track of PIDs rather than searching with `pgrep`: \
a name or pattern also matches other agents' processes.

`bash` output up to 16 KiB is shown whole. Longer output is cut to a view: its first and last 30 lines, with markers naming the lines each gap hides, and its longest lines shortened; binary output is not shown. \
When anything is cut, the view ends by naming a file that holds the whole output: `read` that file, or search it with `bash`, rather than running the command again. \
`bash` takes an optional `grep` pattern: lines matching it in the middle are shown too, with a little context, and a cut line keeps the part around its match; name what you look for (errors, a test's name) when the output may be long. \
To find lines in files, search them with `bash`; to change a file, use `edit` rather than scripting it.";

/// The shell's tool.
pub fn bash() -> Tool {
    tool(
        "bash",
        "`{output, exitCode}`, the output whole, stdout and stderr together. An exit code other than 0 throws, with both on the error; `pipefail` is on",
        "Run a bash command in your working directory, with stdin closed and stdout and stderr merged. \
         Ends with the exit code. Output over 16 KiB is cut to its first and last lines plus the lines matching `grep`; \
         the whole of it is kept in a file the result names.",
        json!({
            "command": { "type": "string", "description": "The command, run with `bash -c`." },
            "grep": { "type": "string", "description": "A regular expression for the lines worth seeing from the middle of long output, besides its head and tail: errors, a test's name." },
            "timeout_ms": { "type": "integer", "description": "How long before the command moves to the background, or, in `background` or a program, is stopped. Default 120000; none in `background`." },
            "background": { "type": "string", "description": BACKGROUND_SAYS }
        }),
        &["command"],
    )
}

/// The file tools.
pub fn files() -> Vec<Tool> {
    vec![
        tool(
            "read",
            "the file's text, whole and without line numbers (a PDF's under a `[page N]` line for each), or the names in a directory as an array",
            "Read a file as whole numbered lines, or list a directory. Returns the lines asked for, \
             stopping before the line that would pass 64 KiB and saying the offset to read on from. \
             A PNG, JPEG, GIF or WebP image is shown as an image, and a PDF as text and pictures, 10 pages at most, \
             with `offset` and `limit` counting pages.",
            json!({
                "path": { "type": "string" },
                "offset": { "type": "integer", "description": "The first line to read, from 1." },
                "limit": { "type": "integer", "description": "How many lines to read. Default: to the end, within the budget." }
            }),
            &["path"],
        ),
        tool(
            "write",
            TEXT,
            "Write a whole file, creating it and its directories if needed. Refused if the file has changed since you last saw it; \
             over a file you never saw, it says what it replaced.",
            json!({
                "path": { "type": "string" },
                "content": { "type": "string" }
            }),
            &["path", "content"],
        ),
        tool(
            "edit",
            TEXT,
            "Replace exact text in a file: one or more replacements, applied in order, each to the text the ones before it left, \
             and written all at once or not at all. Each `old` must occur exactly once (or at least once with `all`); \
             if one does not, nothing is written, and the result names it and shows the file.",
            json!({
                "path": { "type": "string" },
                "edits": {
                    "type": "array",
                    "description": "The replacements, in order. One is `[{\"old\": ..., \"new\": ...}]`.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "old": { "type": "string", "description": "The exact text to replace, including whitespace." },
                            "new": { "type": "string" },
                            "all": { "type": "boolean", "description": "Replace every occurrence." }
                        },
                        "required": ["old", "new"]
                    }
                }
            }),
            &["path", "edits"],
        ),
    ]
}

fn tool(
    name: &str,
    returns: &str,
    description: &str,
    properties: serde_json::Value,
    required: &[&str],
) -> Tool {
    let definition = json!({
        "name": name,
        "description": description,
        "input_schema": { "type": "object", "properties": properties, "required": required },
    });
    Tool {
        name: name.into(),
        definition: definition.to_string(),
        audience: Audience::Both,
        held: false,
        returns: Some(returns.into()),
        shown: None,
    }
}

/// Whether running `tool` again, after an instance was cut off while running
/// it, is the same as running it once: a read, or a write of whole content,
/// which completes as a no-op once it has landed. A command or an edit may
/// not be.
pub fn rerun(tool: &str) -> bool {
    matches!(tool, "read" | "write" | "skill")
}
