//! The tab's exports to the page's JavaScript.
//!
//! The page is glue: the DOM, the socket and IndexedDB. Everything it
//! ships, stores or reads of the brain goes through here, parsed into
//! core's types on the way in.
//!
//! **The calling convention** is one buffer, with no bindings generator:
//! the page asks [`io`] for room, writes its input there (UTF-8 JSON, or a
//! value's bytes), calls an export, and reads the export's output from
//! [`io_ptr`] and [`io_len`]. An export that fails writes `{"error": why}`.
//! Several tabs may be open in one page (a closed tab's replica, taken over
//! to ship what it had not), each by the handle [`open`] returned.

use std::cell::RefCell;

use harness_core::id::{Timestamp, ValueId};
use harness_substrate::{ReplicaId, Status};
use serde_json::{Value, json};

use crate::{Down, Tab, Up};

thread_local! {
    static IO: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static TABS: RefCell<Vec<Option<Tab>>> = const { RefCell::new(Vec::new()) };
}

/// Room for `n` bytes of input.
#[unsafe(no_mangle)]
pub extern "C" fn io(n: usize) -> *mut u8 {
    IO.with_borrow_mut(|io| {
        io.clear();
        io.resize(n, 0);
        io.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn io_ptr() -> *const u8 {
    IO.with_borrow(|io| io.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn io_len() -> usize {
    IO.with_borrow(|io| io.len())
}

/// The input, taken: every export writes its output after reading it.
fn input() -> Vec<u8> {
    IO.take()
}

fn output(value: Value) {
    IO.set(value.to_string().into_bytes());
}

fn error(why: impl std::fmt::Display) {
    output(json!({ "error": why.to_string() }));
}

fn with_tab(handle: u32, f: impl FnOnce(&mut Tab) -> Value) {
    let out = TABS.with_borrow_mut(|tabs| {
        tabs.get_mut(handle as usize)
            .and_then(Option::as_mut)
            .map(f)
    });
    match out {
        Some(value) => output(value),
        None => error("no such tab"),
    }
}

/// Open a tab from the input's first `len` bytes, `{"replica", "records",
/// "kept"}`: its replica id, what its storage holds, and the rows the page
/// kept ([`crate::Kept`]) or null. Returns its handle, or `u32::MAX` with
/// the error.
#[unsafe(no_mangle)]
pub extern "C" fn open(len: usize) -> u32 {
    #[derive(serde::Deserialize)]
    struct Opening {
        replica: ReplicaId,
        records: Vec<harness_core::schema::Record>,
        kept: Option<crate::Kept>,
    }
    let mut text = input();
    text.truncate(len);
    match serde_json::from_slice::<Opening>(&text) {
        Ok(o) => TABS.with_borrow_mut(|tabs| {
            tabs.push(Some(Tab::open(o.replica, o.records, o.kept)));
            output(Value::Null);
            (tabs.len() - 1) as u32
        }),
        Err(e) => {
            error(e);
            u32::MAX
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn close(handle: u32) {
    TABS.with_borrow_mut(|tabs| {
        if let Some(tab) = tabs.get_mut(handle as usize) {
            *tab = None;
        }
    });
}

/// The time the next record will have, which names what it creates.
#[unsafe(no_mangle)]
pub extern "C" fn next(handle: u32) {
    with_tab(handle, |tab| json!(tab.next()));
}

/// Say the batch in the input, at `clock` (milliseconds since the epoch):
/// `{"n", "up"}`, the record's number and the message that ships it. Ship
/// it only once [`writes`] are durable.
#[unsafe(no_mangle)]
pub extern "C" fn say(handle: u32, clock: f64) {
    let batch = input();
    with_tab(handle, |tab| {
        let batch = String::from_utf8_lossy(&batch);
        match tab.say(Timestamp(clock as i64), &batch) {
            Ok(record) => json!({ "n": record.at.n, "up": Up::Record(record) }),
            Err(e) => json!({ "error": format!("not facts: {e}") }),
        }
    });
}

/// Take in the messages from the brain that arrived since the last call:
/// the input's first `len` bytes, a JSON array of them. Returns `{"live",
/// "rows", "answers", "errors"}`: the live progress to show, in order;
/// whether the view moved on ([`changed`] says how); the newest want a
/// step answered, or null; and why each message that could not be read
/// was not, which the others are applied without. With `"missed"` too, a
/// step followed rows other than those held: it and the messages after it
/// were not taken in, and the tab links again.
#[unsafe(no_mangle)]
pub extern "C" fn down(handle: u32, len: usize) {
    let mut text = input();
    text.truncate(len);
    with_tab(handle, |tab| {
        let frames = match serde_json::from_slice::<Vec<&serde_json::value::RawValue>>(&text) {
            Ok(frames) => frames,
            Err(e) => return json!({ "error": format!("not a list of messages: {e}") }),
        };
        let (mut live, mut rows, mut answers, mut errors) = (Vec::new(), false, None, Vec::new());
        for frame in frames {
            match serde_json::from_str::<Down>(frame.get()) {
                Ok(down) => {
                    let answering = match &down {
                        harness_substrate::Down::Step(step) => step.answers,
                        _ => None,
                    };
                    match tab.down(down) {
                        Ok(Some(progress)) => live.push(progress),
                        Ok(None) => {
                            rows = true;
                            answers = answering.max(answers);
                        }
                        Err(missed) => {
                            let missed = missed.to_string();
                            return json!({ "live": live, "rows": rows, "answers": answers, "errors": errors, "missed": missed });
                        }
                    }
                }
                Err(e) => {
                    let start: String = frame.get().chars().take(80).collect();
                    errors.push(format!("not a view: {e}: {start}"));
                }
            }
        }
        json!({ "live": live, "rows": rows, "answers": answers, "errors": errors })
    });
}

/// What the tab says first on a link to a brain that resumes links: its
/// rows' digests by key, `{"task:…": "<16 hex>", …}`.
#[unsafe(no_mangle)]
pub extern "C" fn hold(handle: u32) {
    let out = TABS.with_borrow(|tabs| {
        let tab = tabs.get(handle as usize).and_then(Option::as_ref)?;
        Some(serde_json::to_vec(&tab.hold()).expect("keys and digests serialise"))
    });
    match out {
        Some(bytes) => IO.set(bytes),
        None => error("no such tab"),
    }
}

/// What to ship on connecting: `{"ups"}`, or `{"restored"}` if the brain
/// holds more of this replica than its storage does, and the tab must
/// continue as a new replica.
#[unsafe(no_mangle)]
pub extern "C" fn unsent(handle: u32) {
    with_tab(handle, |tab| match tab.unsent() {
        Ok(records) => {
            let ups: Vec<Up> = records.into_iter().map(Up::Record).collect();
            json!({ "ups": ups })
        }
        Err(restored) => json!({ "restored": { "upto": restored.upto, "next": restored.next } }),
    });
}

/// The records the tab holds: those not yet included, and its newest.
#[unsafe(no_mangle)]
pub extern "C" fn records(handle: u32) {
    with_tab(handle, |tab| json!(tab.records().collect::<Vec<_>>()));
}

/// The writes to make durable, in order: `[{"Put": record} | {"Drop": time}]`.
#[unsafe(no_mangle)]
pub extern "C" fn writes(handle: u32) {
    with_tab(handle, |tab| json!(tab.writes()));
}

/// The rows that changed since the last call: `{"as_of", "set": [[key,
/// row]...], "gone": [key...]}`, each row's bytes copied as the brain wrote
/// them.
#[unsafe(no_mangle)]
pub extern "C" fn changed(handle: u32) {
    let out = TABS.with_borrow_mut(|tabs| {
        let tab = tabs.get_mut(handle as usize).and_then(Option::as_mut)?;
        Some(match tab.changed() {
            Some(changed) => serde_json::to_vec(&changed),
            None => Ok(json!({ "error": "no view has arrived" })
                .to_string()
                .into_bytes()),
        })
    });
    match out {
        Some(Ok(bytes)) => IO.set(bytes),
        Some(Err(e)) => error(e),
        None => error("no such tab"),
    }
}

/// The rows to keep on the device since the last call ([`Tab::to_keep`]),
/// nothing if none, as fields split by U+001E, which JSON text never holds
/// raw: first `{"as_of", "fresh"}`, then each row's key as JSON and its
/// bytes as the brain wrote them, or nothing for a row gone. So the page
/// stores each row as those bytes, decoding and parsing none.
#[unsafe(no_mangle)]
pub extern "C" fn keep(handle: u32) {
    let out = TABS.with_borrow_mut(|tabs| {
        let tab = tabs.get_mut(handle as usize).and_then(Option::as_mut)?;
        let Some(keep) = tab.to_keep() else {
            return Some(Vec::new());
        };
        let room = keep
            .set
            .iter()
            .map(|(_, r)| r.json().len() + 48)
            .sum::<usize>();
        let mut bytes = Vec::with_capacity(room + 64 * (keep.gone.len() + 1));
        let head = json!({ "as_of": keep.as_of, "fresh": keep.fresh });
        bytes.extend_from_slice(head.to_string().as_bytes());
        let mut field = |key: &crate::FaceKey, row: &str| {
            bytes.push(0x1e);
            bytes.extend_from_slice(json!(key).to_string().as_bytes());
            bytes.push(0x1e);
            bytes.extend_from_slice(row.as_bytes());
        };
        for (key, row) in &keep.set {
            field(key, row.json());
        }
        for key in &keep.gone {
            field(key, "");
        }
        Some(bytes)
    });
    match out {
        Some(bytes) => IO.set(bytes),
        None => error("no such tab"),
    }
}

/// Where record `n` stands: `"pending"`, `"included"`, or
/// `{"refused": why}`.
#[unsafe(no_mangle)]
pub extern "C" fn status(handle: u32, n: f64) {
    with_tab(handle, |tab| match tab.status(n as u64) {
        Status::Pending => json!("pending"),
        Status::Included => json!("included"),
        Status::Refused(why) => json!({ "refused": why.why.to_string() }),
    });
}

/// Whether everything the tab said is included.
#[unsafe(no_mangle)]
pub extern "C" fn settled(handle: u32) -> u32 {
    TABS.with_borrow(|tabs| {
        tabs.get(handle as usize)
            .and_then(Option::as_ref)
            .is_some_and(Tab::settled) as u32
    })
}

/// The id of the input's bytes, as the facts that name a value write it.
#[unsafe(no_mangle)]
pub extern "C" fn digest() {
    output(json!(ValueId::of(&input()).to_string()));
}
