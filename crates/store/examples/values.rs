//! What collecting values would free, counted and changing nothing.
//!
//! `values <db> [<days>]` reads a brain's store read-only (take a copy of a
//! live one with `dev/snapshot`) and sorts every stored value by what still
//! names it. A value is reachable from three roots:
//!
//! - the **retained records**: those within `<days>` (default 14, the
//!   refold window) of the newest record, and every `Launched` record, as
//!   if the other kinds declared they were kept behind a seed only that
//!   long;
//! - the **state**: the brain's state at its newest record, which is what a
//!   seed written now holds, folded by this program;
//! - the **live contexts**: the entries of every task not done.
//!
//! It prints how many values and bytes each root names, the state's by
//! the field of the state that names them, and the values none of the three
//! names: what collection could free. It also prints what it could free if
//! the state named only the live contexts, which is the bound on what
//! forgetting records alone can do. Unreachable values are grouped by the
//! fact that last named them, as `Fact.Event`.
//!
//! The state is a typed fold; finding the values in it is not: it is
//! serialised, and every 64-hex string in it that is a stored value's id
//! counts as naming that value. Ids are BLAKE3 digests, so a string that
//! is one by chance does not happen.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

use ciborium::Value;
use harness_core::fact::Fact;
use harness_core::id::ValueId;
use harness_core::schema::Brain;
use harness_store::Store;
use harness_substrate::{Open, What};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: values <db> [<days>]")?;
    let days: i64 = match args.next() {
        Some(days) => days.parse().map_err(|e| format!("<days>: {e}"))?,
        None => 14,
    };
    let started = Instant::now();
    let store = Store::read(&path).map_err(|e| format!("{path}: {e}"))?;
    let sizes: HashMap<ValueId, u64> = store
        .sizes()
        .map_err(|e| e.to_string())?
        .into_iter()
        .collect();
    let records = store.bare().map_err(|e| e.to_string())?;
    eprintln!(
        "read {} records in {:.1}s",
        records.len(),
        started.elapsed().as_secs_f64()
    );

    let newest = records.iter().map(|(r, _)| r.clock.0).max().unwrap_or(0);
    let cutoff = newest - days * DAY_MS;
    let mut retained = HashSet::new();
    let mut last: HashMap<ValueId, String> = HashMap::new();
    for (record, carried) in &records {
        let mut named: Vec<(ValueId, String)> =
            carried.iter().map(|v| (*v, "carried".to_owned())).collect();
        let mut launched = false;
        if let What::Said(batch) = &record.what {
            for fact in &batch.facts {
                launched |= matches!(fact, Fact::Launched(_));
                let kind = kind(fact);
                named.extend(fact.values().into_iter().map(|v| (v, kind.clone())));
            }
        }
        let keep = launched || record.clock.0 >= cutoff;
        for (value, kind) in named {
            if keep {
                retained.insert(value);
            }
            last.insert(value, kind);
        }
    }

    let folding = Instant::now();
    let (brain, _) = Brain::open(store.replica(), store, "values dry run", Open::Seeded)
        .map_err(|e| format!("{path}: {e:?}"))?;
    eprintln!("folded in {:.1}s", folding.elapsed().as_secs_f64());
    let state = brain.state();
    let mut by_field: BTreeMap<String, HashSet<ValueId>> = BTreeMap::new();
    match Value::serialized(state).map_err(|e| e.to_string())? {
        Value::Map(fields) => {
            for (field, value) in fields {
                let field = field.as_text().unwrap_or("?").to_owned();
                ids(&value, &sizes, by_field.entry(field).or_default());
            }
        }
        _ => return Err("the state did not serialise as a map".into()),
    }
    let in_state: HashSet<ValueId> = by_field.values().flatten().copied().collect();
    let mut live = HashSet::new();
    for task in state.tasks().filter(|t| !t.is_done()) {
        for (_, entry) in task.head().map(|h| state.context(h)).unwrap_or_default() {
            ids(
                &Value::serialized(entry).map_err(|e| e.to_string())?,
                &sizes,
                &mut live,
            );
        }
    }

    let total = Count::of(sizes.keys(), &sizes);
    println!("stored:                {total}");
    println!(
        "retained records name: {} ({days} days, and Launched)",
        Count::of(&retained, &sizes)
    );
    println!("the state names:       {}", Count::of(&in_state, &sizes));
    for (field, named) in &by_field {
        if !named.is_empty() {
            println!("  {field:<20} {}", Count::of(named, &sizes));
        }
    }
    println!("live contexts name:    {}", Count::of(&live, &sizes));
    let reached = |also: &HashSet<ValueId>| -> Vec<ValueId> {
        (sizes.keys())
            .filter(|v| !retained.contains(v) && !live.contains(v) && !also.contains(v))
            .copied()
            .collect()
    };
    println!();
    println!("unreachable from all three:");
    unreachable(&reached(&in_state), &sizes, &last);
    println!();
    println!("unreachable if the state named only the live contexts:");
    unreachable(&reached(&HashSet::new()), &sizes, &last);
    Ok(())
}

/// The fact's variant and its event's, as `Call.Settled`.
fn kind(fact: &Fact) -> String {
    let variant = |v: &serde_json::Value| match v {
        serde_json::Value::String(name) => Some(name.clone()),
        serde_json::Value::Object(map) => map.keys().next().cloned(),
        _ => None,
    };
    let json = serde_json::to_value(fact).unwrap_or_default();
    let outer = variant(&json).unwrap_or_else(|| "?".into());
    let event = json.get(&outer).and_then(|inner| match inner {
        serde_json::Value::Array(parts) => parts.last().and_then(variant),
        _ => None,
    });
    match event {
        Some(event) => format!("{outer}.{event}"),
        None => outer,
    }
}

/// Every stored value's id in `value`, into `out`.
fn ids(value: &Value, sizes: &HashMap<ValueId, u64>, out: &mut HashSet<ValueId>) {
    match value {
        Value::Text(text) if text.len() == 64 => {
            if let Ok(id) = text.parse::<ValueId>()
                && sizes.contains_key(&id)
            {
                out.insert(id);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| ids(v, sizes, out)),
        Value::Map(pairs) => pairs.iter().for_each(|(k, v)| {
            ids(k, sizes, out);
            ids(v, sizes, out);
        }),
        Value::Tag(_, inner) => ids(inner, sizes, out),
        _ => {}
    }
}

/// Print `values`, in total and by the fact that last named each.
fn unreachable(values: &[ValueId], sizes: &HashMap<ValueId, u64>, last: &HashMap<ValueId, String>) {
    println!("  {}", Count::of(values, sizes));
    let mut by_kind: BTreeMap<&str, Vec<ValueId>> = BTreeMap::new();
    for value in values {
        let kind = last.get(value).map_or("no record", String::as_str);
        by_kind.entry(kind).or_default().push(*value);
    }
    let mut by_kind: Vec<_> = by_kind
        .into_iter()
        .map(|(k, v)| (k, Count::of(&v, sizes)))
        .collect();
    by_kind.sort_by_key(|(_, c)| std::cmp::Reverse(c.bytes));
    for (kind, count) in by_kind {
        println!("  {kind:<28} {count}");
    }
}

/// How many values, and their bytes.
struct Count {
    values: usize,
    bytes: u64,
}

impl Count {
    fn of<'a>(
        values: impl IntoIterator<Item = &'a ValueId>,
        sizes: &HashMap<ValueId, u64>,
    ) -> Count {
        let mut count = Count {
            values: 0,
            bytes: 0,
        };
        for value in values {
            count.values += 1;
            count.bytes += sizes.get(value).copied().unwrap_or(0);
        }
        count
    }
}

impl std::fmt::Display for Count {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mb = self.bytes as f64 / 1e6;
        write!(f, "{:>7} values {:>9.1} MB", self.values, mb)
    }
}
