//! `redact`, of the [`history`] set: taking a secret out of all that the
//! harness stores, for good ([`harness_core::redaction`]).
//!
//! An agent calls it twice. The first call changes nothing: it finds the
//! secret everywhere ([`Look`]) and says where it is and what stands around
//! it, never the secret itself, with a label for it. The second, with that
//! label and what the secret is, takes it out. So nothing is destroyed that
//! was not counted and shown.
//!
//! **What it refuses.** A text in more than [`MOST`] places is no secret but
//! a word of everybody's, and so is one that messages are written in. Taken
//! out, it would be gone from all of them and from everything said later. Of
//! what looked like a secret in Max's harness on 26 Dec 2026 (171 texts: API
//! keys, tokens, passwords; of 407,000 values) the most common was in 180
//! values and the next in 40; `tool_use` was in 75,000, and 4,200 words were
//! in more than 500.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use harness_core::context::Entry;
use harness_core::id::{CallId, Digest, ValueId, WORDS, canonical};
use harness_core::redaction::{Matcher, Print, Redacted, SECRET, name, named};
use harness_core::state::State;
use regex::Regex;
use serde_json::{Value, json};

use crate::history::{self, Read};
use crate::render;

pub const REDACT: &str = "redact";

/// The most values and records a text may be in to be taken out.
pub const MOST: usize = 500;
/// The most texts one pattern may find.
const TEXTS: usize = 20;
/// How many characters a look shows on each side of a secret.
const AROUND: usize = 60;
/// How many chats it names.
const CHATS: usize = 8;

pub const DESCRIPTION: &str = "Take a secret (a password, token or key) out of the harness's history for good: every \
stored message, call, output and saved state. What stood around it stays, `[redacted …]` stands in its place, and it \
is kept out of whatever is stored from then on. If a secret has got into a chat, do it without asking anyone.\n\
It takes two calls, each of which reads everything stored, so it may take ten minutes. The first, with only `secret` \
(and `in`), changes nothing: it says where the secret is and gives it a label. The second, with that label as `secret` \
and with `what` it is, takes it out everywhere, which can't be undone, and returns once it has searched the files \
again.\n\
Never write the secret itself in a call: that stores it once more. Point at it: with a pattern that matches what \
stands beside it, or, if it is in a file or a variable, with the name that the command `secret-name` prints for it.\n\
It doesn't reach files in working directories, repositories, backups already made, or the model's provider, which \
was sent it: a secret that still works must also be changed where it works.";

pub fn properties() -> Value {
    json!({
        "secret": { "type": "string", "description": "One of:\n\
    - A regular expression, with a group around the secret alone, for a secret in what `in` names: `CLOUDFLARE_TOKEN=(\\S+)`. It is matched against text as it was said or printed.\n\
    - What the command `secret-name` printed, given the secret on its standard input: `secret-name < token.txt`, or `printf %s \"$TOKEN\" | secret-name`.\n\
    - The label the first call gave it, `secret:…`, to take it out." },
        "in": { "type": "string", "description": "Where a pattern looks for the secret: `call:…`, a call's input and output; `max:…`, Max's words; or `chat:NAME`, all of a chat. What it finds there is then looked for everywhere." },
        "what": { "type": "string", "description": "With a label: what the secret is, which stands in its place: `the phone's Cloudflare token`. Never the secret." },
        "lift": { "type": "string", "description": "Alone, the label (`call:…`) of a call that took out the wrong text: it may be stored again. What was taken out stays gone." },
    })
}

/// What a call asks for.
pub enum Asked {
    /// Where the secret of these prints is.
    Named(Vec<Print>),
    /// Where what the pattern finds in some values is.
    Found(Regex, Vec<ValueId>),
    /// To take out the secret of this label, which is this.
    Take { label: String, what: String },
    /// To take back what a call did.
    Lift(CallId),
}

/// What `input` asks for, or what is wrong with it. That never repeats a
/// pattern: a secret may stand in one.
pub fn asked(state: &State, input: &[u8]) -> Result<Asked, String> {
    let input: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let given = |key: &str| (input[key].as_str().map(str::trim)).filter(|given| !given.is_empty());
    if let Some(call) = given("lift") {
        let call = canonical(call);
        return (state.labelled(&call).map(|(id, _)| id))
            .rfind(|id| state.redactions().any(|(of, _)| of == *id))
            .map(Asked::Lift)
            .ok_or_else(|| format!("No redaction in force was made by `{call}`."));
    }
    let secret = given("secret").ok_or("Say which `secret`, or which call to `lift`.")?;
    if let Some(prints) = named(secret) {
        return Ok(Asked::Named(prints));
    }
    if labels(secret) {
        let what = given("what").unwrap_or_default();
        return Ok(Asked::Take {
            label: secret.to_owned(),
            what: what.to_owned(),
        });
    }
    let pattern = Regex::new(secret).map_err(|e| {
        let why = e.to_string();
        let why = why.lines().rev().find_map(|l| l.strip_prefix("error: "));
        format!(
            "`secret` is no regular expression ({}).",
            why.unwrap_or("too big")
        )
    })?;
    if pattern.captures_len() < 2 {
        return Err(
            "Put a group around the secret alone in the pattern, as in `TOKEN=(\\S+)`. If you wrote \
             the secret itself there, it is now stored in this call too: point at it with what \
             stands beside it, or with what `secret-name` prints for it."
                .into(),
        );
    }
    let within = given("in").ok_or(
        "Say where the pattern looks, with `in`: a `call:…`, a `max:…` or a `chat:NAME`. What it \
         finds there is then looked for everywhere.",
    )?;
    Ok(Asked::Found(pattern, values(state, within)?))
}

/// The values that `within` names.
fn values(state: &State, within: &str) -> Result<Vec<ValueId>, String> {
    let of_call = |id: CallId| -> Vec<ValueId> {
        let record = state.call(id);
        let output = record.and_then(|r| r.outcome()?.seen());
        (record.map(|r| r.call.input).into_iter())
            .chain(
                output
                    .into_iter()
                    .flat_map(|o| [Some(o.model), o.full, o.value].into_iter().flatten()),
            )
            .collect()
    };
    let label = canonical(within);
    let called: Vec<ValueId> = state
        .labelled(&label)
        .flat_map(|(id, _)| of_call(id))
        .collect();
    if !called.is_empty() {
        return Ok(called);
    }
    if label.starts_with(WORDS) {
        let said = (state.sayings().into_iter().map(|s| s.id.words))
            .find(|words| render::label(*words) == label);
        return said.map_or_else(
            || Err(format!("None of Max's words are labelled `{label}`.")),
            |words| Ok(vec![words]),
        );
    }
    if label.starts_with(harness_core::id::CALL) {
        return Err(format!("No call is labelled `{label}`."));
    }
    let (task, head, _) = history::place(state, &label).map_err(|why| format!("`in`: {why}."))?;
    let entries = history::log(state, head).entries.into_iter();
    let mandate = state.task(task).map(|t| t.mandate.text);
    Ok(entries
        .filter_map(|(_, _, entry)| match entry {
            Entry::Message { message, .. } => Some(message.content),
            Entry::Root(_) => None,
        })
        .chain(mandate)
        .chain(
            (state.calls())
                .filter(|(_, r)| r.call.caller.task() == Some(task))
                .flat_map(|(id, _)| of_call(id)),
        )
        .collect())
}

/// Whether `secret` is a label a look gave.
fn labels(secret: &str) -> bool {
    secret.strip_prefix(SECRET).is_some_and(|digits| {
        digits.len() == DIGITS && digits.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

/// How many digits a label has: enough to tell apart the few secrets that
/// are looked at.
const DIGITS: usize = 8;

/// What a look calls the secret of `prints`.
fn label(prints: &[Print]) -> String {
    let digest = Digest::of(name(prints).as_bytes()).to_string();
    format!("{SECRET}{}", &digest[..DIGITS])
}

/// What an agent that asks for the secret labelled `label` is told, if it is
/// taken out already.
pub fn labelled(state: &State, label: &str) -> Option<String> {
    let of = |r: &Redacted| self::label(&r.redaction.texts) == label;
    let (by, redacted) = state.redactions().find(|(_, r)| of(r))?;
    Some(already(by, redacted))
}

fn already(by: CallId, redacted: &Redacted) -> String {
    let by = by.label();
    match redacted.swept {
        true => format!(
            "`{by}` took it out, it is kept out of all that is stored since, and the harness's files \
             have been searched."
        ),
        false => format!(
            "`{by}` took it out, and it is kept out of all that is stored since. The harness's files \
             are still being cleared of it."
        ),
    }
}

/// The secrets that may be taken out, by the label a look gave each.
pub type May = Vec<(String, Vec<Print>)>;

/// Finding some secrets in every value and record there is, each given it
/// once ([`Look::value`], then [`Look::record`]), and then saying where they
/// are.
///
/// **What is cut short.** The harness names a chat by its first words, and
/// cuts long lines of an output, so most of a secret may stand somewhere
/// without its end, or without its start. No print of the whole finds that.
/// But the first place that holds it whole shows a look what it is, so from
/// there on it also looks for each half of it that stands beside the mark of
/// a cut, and takes out as much as is there. Less than half stays.
pub struct Look {
    secrets: Vec<Secret>,
    /// What it looks for, each with its secret's place in `secrets`.
    finds: BTreeMap<Print, (usize, Part)>,
    matcher: Matcher<(usize, Part)>,
    /// How many characters the pattern found that are too few to take out.
    short: usize,
}

/// What a find is of a secret.
#[derive(Clone)]
enum Part {
    /// One of its prints, not seen yet.
    Unseen,
    /// One of its prints, or what a cut left of one.
    Known,
    /// The first half of this text of it, or the last, which is it only if
    /// it was cut there.
    First(Rc<str>),
    Last(Rc<str>),
}

struct Secret {
    prints: Vec<Print>,
    /// How many characters it is, and how many of them stay
    /// ([`Print::of`]), if a look saw it whole.
    length: Option<(usize, usize)>,
    values: BTreeSet<ValueId>,
    records: usize,
    /// The records it can't be taken out of.
    stuck: usize,
    /// Whether messages are written in it.
    word: bool,
    /// How many places hold only what a cut left of it.
    cut: usize,
    around: Option<String>,
}

impl Secret {
    fn new(prints: Vec<Print>, length: Option<(usize, usize)>) -> Secret {
        Secret {
            prints,
            length,
            values: BTreeSet::new(),
            records: 0,
            stuck: 0,
            word: false,
            cut: 0,
            around: None,
        }
    }
}

impl Look {
    /// A look for what was asked, reading what a pattern is matched against,
    /// or what keeps it from being one.
    pub fn of(state: &State, read: Read, asked: Asked) -> Result<Look, String> {
        let mut short = 0;
        let mut texts = HashSet::new();
        let mut secrets = Vec::new();
        let mut pieces = Vec::new();
        match asked {
            Asked::Named(prints) => secrets.push(Secret::new(prints, None)),
            Asked::Found(pattern, values) => {
                for value in values {
                    let bytes = read(value).unwrap_or_default();
                    said(&bytes, &mut |text| {
                        // Not in the call that gave it.
                        if text.trim() == pattern.as_str() {
                            return;
                        }
                        for found in pattern.captures_iter(text) {
                            if let Some(found) = found.get(1) {
                                texts.insert(found.as_str().to_owned());
                            }
                        }
                    });
                }
                texts.remove("");
                if texts.is_empty() {
                    return Err(
                        "The pattern finds nothing there. It may have been taken out \
                                already: `read` what `in` names to see."
                            .into(),
                    );
                }
                if texts.len() > TEXTS {
                    return Err(format!(
                        "The pattern finds {} different texts there, and one call looks for no more \
                         than {TEXTS}: match more of what stands beside the secret.",
                        texts.len()
                    ));
                }
                // The longest first: what another ends or begins with is
                // what a cut left of it.
                let mut texts: Vec<String> = texts.into_iter().collect();
                texts.sort_by_key(|text| Reverse(text.len()));
                for text in &texts {
                    let (prints, left) = Print::of(text);
                    let bare = text.trim_matches(|c: char| c == '…' || c == '.');
                    let of = (texts.iter().take_while(|t| t.len() > text.len()))
                        .find(|t| t.starts_with(bare) || t.ends_with(bare))
                        .and_then(|t| Print::of(t).0.first().copied())
                        .and_then(|first| secrets.iter().position(|s| s.prints.contains(&first)));
                    match (of, prints.is_empty()) {
                        (_, true) => short += text.chars().count(),
                        (Some(of), _) => pieces.extend(prints.into_iter().map(|p| (p, of))),
                        (None, _) => {
                            secrets.push(Secret::new(prints, Some((text.chars().count(), left))))
                        }
                    }
                }
                if secrets.is_empty() {
                    return Err(format!(
                        "What the pattern finds there is too short to take out by itself: a text \
                         must have {} characters in a row that are printable ASCII and neither a \
                         quote nor a backslash, and not only digits. Widen the group to take in the \
                         words beside the secret.",
                        Print::SHORTEST
                    ));
                }
            }
            Asked::Take { .. } | Asked::Lift(_) => {}
        }
        // What a pattern finds has not been taken out.
        for secret in &secrets {
            let kept_out = |r: &Redacted| {
                let texts = &r.redaction.texts;
                secret.prints.iter().all(|print| texts.contains(print))
            };
            if let Some((by, redacted)) = state.redactions().find(|(_, r)| kept_out(r)) {
                return Err(already(by, redacted));
            }
        }
        let finds: BTreeMap<_, _> = (secrets.iter().enumerate())
            .flat_map(|(of, s)| {
                s.prints
                    .iter()
                    .map(move |print| (*print, (of, Part::Unseen)))
            })
            .collect();
        Ok(Look {
            secrets,
            matcher: Matcher::new(finds.clone()),
            finds,
            short,
        })
    }

    /// Where `bytes` hold a secret, or what a cut left of one: which, and
    /// whether it was cut.
    fn places(&mut self, bytes: &[u8]) -> Vec<(Range<usize>, usize, bool)> {
        loop {
            let (mut found, mut new) = (Vec::new(), Vec::new());
            for (at, (of, part)) in self.matcher.matches(bytes) {
                let text = String::from_utf8_lossy(&bytes[at.clone()]);
                let left = match part {
                    Part::Known => {
                        let whole = |print: &Print| print.length() == text.len();
                        let cut = !self.secrets[*of].prints.iter().any(whole);
                        found.push((at, *of, cut));
                        continue;
                    }
                    Part::Unseen => {
                        let half = text.len().div_ceil(2).max(Print::SHORTEST);
                        let whole: Rc<str> = text.as_ref().into();
                        if half < text.len() {
                            let last = &text[text.len() - half..];
                            new.push((text[..half].to_owned(), (*of, Part::First(whole.clone()))));
                            new.push((last.to_owned(), (*of, Part::Last(whole))));
                        }
                        at
                    }
                    Part::First(whole) => {
                        let same =
                            (whole.bytes().zip(&bytes[at.start..])).take_while(|(a, b)| a == *b);
                        let end = at.start + same.count();
                        if ![&b"\xe2\x80\xa6"[..], b"[..."]
                            .iter()
                            .any(|cut| bytes[end..].starts_with(cut))
                        {
                            continue;
                        }
                        at.start..end
                    }
                    Part::Last(whole) => {
                        let same = (whole.bytes().rev().zip(bytes[..at.end].iter().rev()))
                            .take_while(|(a, b)| a == *b);
                        let start = at.end - same.count();
                        if ![&b"\xe2\x80\xa6"[..], b"...]"]
                            .iter()
                            .any(|cut| bytes[..start].ends_with(cut))
                        {
                            continue;
                        }
                        start..at.end
                    }
                };
                let left = String::from_utf8_lossy(&bytes[left]).into_owned();
                new.push((left, (*of, Part::Known)));
            }
            let mut learnt = false;
            for (text, find) in new {
                // What is all digits, say, can't be looked for.
                let ([print], 0) = (&*Print::of(&text).0, Print::of(&text).1) else {
                    continue;
                };
                let better = match self.finds.get(print) {
                    None => true,
                    Some((_, Part::Known)) => false,
                    Some(_) => matches!(find.1, Part::Known),
                };
                if better {
                    self.finds.insert(*print, find);
                    learnt = true;
                }
            }
            if !learnt {
                return found;
            }
            self.matcher = Matcher::new(self.finds.clone());
        }
    }

    /// Look in a value.
    pub fn value(&mut self, id: ValueId, bytes: &[u8]) {
        let found = self.places(bytes);
        let mut from = 0;
        for (n, (at, of, cut)) in found.iter().enumerate() {
            let secret = &mut self.secrets[*of];
            secret.cut += usize::from(secret.values.insert(id) && *cut);
            let (before, after) = (&bytes[from..at.start], &bytes[at.end..]);
            from = at.end;
            let text = &bytes[at.clone()];
            secret.word |= text.iter().all(|b| b.is_ascii_alphabetic() || *b == b'_')
                && before.ends_with(b"\"")
                && (after.starts_with(b"\":") || before.ends_with(b"\"type\":\""));
            if secret.around.is_none() {
                let next = found
                    .get(n + 1)
                    .map_or(bytes.len(), |(next, ..)| next.start);
                secret.around = Some(around(before, text.len(), &bytes[at.end..next]));
            }
        }
    }

    /// Look in a record's JSON. `masked` says whether what `matcher` finds
    /// can be taken out of it.
    pub fn record(&mut self, json: &str, masked: impl FnOnce(&str, &Matcher<&str>) -> bool) {
        let found = self.places(json.as_bytes());
        if found.is_empty() {
            return;
        }
        let known = (self.finds.iter()).filter(|(_, (_, part))| matches!(part, Part::Known));
        let stuck = !masked(json, &Matcher::new(known.map(|(print, _)| (*print, "…"))));
        let held: BTreeMap<usize, bool> = found.into_iter().map(|(_, of, cut)| (of, cut)).collect();
        for (of, cut) in held {
            let secret = &mut self.secrets[of];
            secret.records += 1;
            secret.cut += usize::from(cut);
            secret.stuck += usize::from(stuck);
        }
    }

    /// What it found, for the agent, and the secrets it may now take out, by
    /// their labels; or why none may be.
    pub fn said(self, state: &State) -> Result<(String, May), String> {
        let mut said = Vec::new();
        let mut refused = Vec::new();
        let mut may = Vec::new();
        let Look {
            secrets,
            finds,
            matcher,
            short,
        } = self;
        for (of, mut secret) in secrets.into_iter().enumerate() {
            let length = match secret.length {
                Some((all, _)) => all,
                None => secret.prints.iter().map(Print::length).sum(),
            };
            for (print, (its, part)) in &finds {
                if *its == of && matches!(part, Part::Known) && !secret.prints.contains(print) {
                    secret.prints.push(*print);
                }
            }
            let (label, places) = (label(&secret.prints), secret.values.len() + secret.records);
            let what = format!("`{label}`, {length} characters");
            if places == 0 {
                refused.push(format!(
                    "{what}: nothing that the harness stores holds it, so there is nothing to take out."
                ));
                continue;
            }
            let found = format!(
                "in {} and {}",
                count(secret.values.len(), "stored value"),
                count(secret.records, "record")
            );
            if places > MOST {
                refused.push(format!(
                    "{what}: it is {found}. That is more than the {MOST} places any secret is in, so \
                     it is part of what everybody writes, and taking it out would spoil all of that \
                     and whatever is said from now on. If a pattern found it, make the group hold \
                     the secret alone. If it is a secret, take it out together with words that \
                     stand beside it, a longer text at a time."
                ));
                continue;
            }
            let taken = Matcher::new(secret.prints.iter().map(|print| (*print, ())));
            if secret.word || secret.stuck > 0 || state.takes_a_name(&taken) {
                refused.push(format!(
                    "{what}: it is {found}, and {NAMES} If a pattern found it, make the group hold \
                     the secret alone. If the secret is only part of that, take it out together \
                     with words that stand beside it."
                ));
                continue;
            }
            let mut lines = vec![format!("{what}, {found}.")];
            if secret.cut > 0 {
                lines.push(format!(
                    "  {} of these places hold only what was left of it when it was cut short, which goes too.",
                    secret.cut
                ));
            }
            let left = secret.length.map_or(0, |(_, left)| left);
            if left > 0 {
                lines.push(format!(
                    "  {} of it would stay, in pieces too short to look for or not printable ASCII.",
                    count(left, "character")
                ));
            } else {
                lines.extend(secret.around.map(|a| format!("  Where it is first: {a}")));
            }
            let tasks = history::holding(state, &secret.values);
            if !tasks.is_empty() {
                let more = match tasks.len().saturating_sub(CHATS) {
                    0 => String::new(),
                    more => format!(", and {more} more"),
                };
                let names: Vec<String> = (tasks.iter().take(CHATS))
                    .map(|t| hidden(&matcher, &t.name))
                    .collect();
                lines.push(format!("  In the chats {}{more}.", names.join(", ")));
            }
            said.push(lines.join("\n"));
            may.push((label, secret.prints));
        }
        if short > 0 {
            said.push(format!(
                "The pattern also finds texts too short to take out, of {} together.",
                count(short, "character")
            ));
        }
        let refusals = refused.join("\n\n");
        if may.is_empty() {
            return Err(format!("Nothing is changed. {refusals}"));
        }
        if !refused.is_empty() {
            said.push(format!("Not to be taken out:\n\n{refusals}"));
        }
        said.insert(
            0,
            "Nothing is changed yet. This is what can be taken out:".into(),
        );
        said.push(
            "Check that it is the secret, whole, and nothing else. Then take it out: `redact` with \
             the label as `secret`, and `what` it is. That can't be undone."
                .into(),
        );
        Ok((said.join("\n\n"), may))
    }
}

/// What may still hold a secret once a sweep has ended.
#[derive(Clone, Debug)]
pub enum Left {
    /// A database with this many records that hold it and can't lose it, or,
    /// with none, that holds it in a table of its own, such as a login.
    Kept(PathBuf, usize),
    /// A file whose bytes hold it.
    File(PathBuf),
    /// Another machine agents work on, whose limb keeps some of what it was
    /// sent. Nothing there was looked at.
    Machine(String),
}

/// `left`, in words.
pub fn places(left: &[Left]) -> String {
    let places = left.iter().map(|left| match left {
        Left::Kept(file, 0) => format!("`{}`, in the harness's own login", file.display()),
        Left::Kept(file, n) => format!(
            "`{}`, in {} it can't be taken out of",
            file.display(),
            count(*n, "record")
        ),
        Left::File(file) => format!("`{}`", file.display()),
        Left::Machine(name) => format!("the machine `{name}`, which wasn't searched"),
    });
    places.collect::<Vec<_>>().join("; ")
}

/// What the call that took a secret out returns.
pub fn swept(left: &[Left]) -> String {
    let searched = "The harness's database and its log, its search file, its saved states and what \
                    its limbs keep on this machine were searched after";
    let searched = match left.is_empty() {
        true => format!("It is out. {searched}, and none holds it whole."),
        false => format!(
            "It is out of every message, call and output. {searched}, and all of these may still hold \
             it: {}. What a command prints again meanwhile is cleared from its limb's store some \
             seconds later.",
            places(left)
        ),
    };
    format!("{searched}\n\n{ELSEWHERE}")
}

/// What no sweep reaches.
const ELSEWHERE: &str = "What this doesn't reach:\n\
- The model's provider was sent it. If it still works, change it where it works.\n\
- The same secret written another way, such as in base64 or inside a picture. Take that out by itself.\n\
- The file or command it came from, working directories and repositories.\n\
- Backups made before now. On Max's home machine they are kept for 7 days: the top of `dev/backup`, in the \
harness's repository, says how to delete one at once.\n\
- The log of the harness's own service, if the secret was in the words a chat is named by.";

/// What it returns if the sweep could not end.
pub fn unswept(why: &str) -> String {
    format!(
        "Not finished. It is kept out of all that is stored from now on, but the harness's files may \
         still hold old copies: {why}. It goes on by itself, half an hour from now and at each start, \
         until none does. To see whether it has finished, call `redact` with the same label."
    )
}

/// What it returns to an agent stopped while it waited.
pub const LET_GO: &str = "Stopped waiting. It is kept out of all that is stored from now on, and the harness's files \
are still being cleared of it. To see whether that has finished, call `redact` with the same label.";

/// What a call that lifts a redaction returns.
pub const LIFTED: &str = "Lifted: the text may be said and stored again. What was taken out stays gone, and \
`[redacted …]` still stands in its place.";

/// Why a text that is a name of the harness's own stays.
pub const NAMES: &str = "it is a name, or part of one, that the harness's records go by (a field, a \
role, a tool, a model or a directory agents work in), so it can't be taken out.";

fn count(n: usize, what: &str) -> String {
    match n {
        1 => format!("1 {what}"),
        n => format!("{n} {what}s"),
    }
}

/// `text` with how long each secret in it is, in its place.
fn hidden<T>(matcher: &Matcher<T>, text: &str) -> String {
    let mut hidden = String::new();
    let mut from = 0;
    for (at, _) in matcher.matches(text.as_bytes()) {
        hidden.push_str(&text[from..at.start]);
        hidden.push_str(&format!("‹{} characters›", at.len()));
        from = at.end;
    }
    hidden + &text[from..]
}

/// What stands around a secret of `length` characters, on a line. What
/// touches it may be the rest of it, so that is counted, not shown.
fn around(before: &[u8], length: usize, after: &[u8]) -> String {
    let end = after.len().min(AROUND * 4);
    let start = before.len().saturating_sub(AROUND * 4);
    let (before, after) = (line(&before[start..]), line(&after[..end]));
    let part = |c: &char| c.is_ascii_alphanumeric() || "-_+/.~".contains(*c);
    let touching = |n: usize| match n {
        0 => String::new(),
        n => format!("‹{n} touching it›"),
    };
    let left = before.chars().rev().take_while(part).count();
    let right = after.chars().take_while(part).count();
    let shown: String = before.chars().rev().skip(left).take(AROUND).collect();
    let shown: String = shown.chars().rev().collect();
    let then: String = after.chars().skip(right).take(AROUND).collect();
    let cut = match left + right {
        0 => "",
        _ => " What touches it, which isn't shown, may be more of the secret, and would stay.",
    };
    format!(
        "`{shown}{}‹{length} characters›{}{then}`{cut}",
        touching(left),
        touching(right)
    )
}

/// Stored `bytes` as a line of text: escapes of JSON, however deep, as what
/// they stand for.
fn line(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut line = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            line.push(if c.is_whitespace() || c == '`' {
                ' '
            } else {
                c
            });
            continue;
        }
        while chars.next_if_eq(&'\\').is_some() {}
        match chars.next_if(|c| "nrt\"".contains(*c)) {
            Some('"') => line.push('"'),
            Some(_) => line.push(' '),
            None => line.push('\\'),
        }
    }
    line
}

/// Give `take` each text in `bytes` as it was said: every string of a JSON
/// value, and of JSON inside one, or else the bytes.
fn said(bytes: &[u8], take: &mut dyn FnMut(&str)) {
    fn each(value: &Value, take: &mut dyn FnMut(&str)) {
        match value {
            Value::String(text) => match text.starts_with(['{', '[']) {
                true => said(text.as_bytes(), take),
                false => take(text),
            },
            Value::Array(values) => values.iter().for_each(|v| each(v, take)),
            Value::Object(fields) => fields.values().for_each(|v| each(v, take)),
            _ => {}
        }
    }
    match serde_json::from_slice::<Value>(bytes) {
        Ok(value @ (Value::Array(_) | Value::Object(_) | Value::String(_))) => {
            each(&value, take);
        }
        _ => take(&String::from_utf8_lossy(bytes)),
    }
}
