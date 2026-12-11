//! How long a brain's database takes to fold, and what Max owes to read
//! from the folded state, as the face reads it for every view:
//!
//! ```text
//! fold_cost DB
//! ```
//!
//! Opens DB without writing; run it on a copy of a stopped brain's.

use std::hint::black_box;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use harness_core::id::Timestamp;
use harness_core::schema;
use harness_store::Store;

const READS: u32 = 200;

fn main() {
    let Some(db) = std::env::args().nth(1) else {
        eprintln!("usage: fold_cost DB");
        std::process::exit(2);
    };
    let started = Instant::now();
    let store = Store::read(&db).unwrap_or_else(|e| panic!("the database {db} opens: {e}"));
    let (decider, _) = schema::Brain::open(store.replica(), store)
        .unwrap_or_else(|e| panic!("the database {db} reads: {e}"));
    let fold = started.elapsed();
    let state = decider.state();
    let now = Timestamp(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64),
    );
    let lines = state.owed(now).lines.len();
    let started = Instant::now();
    for _ in 0..READS {
        black_box(state.owed(now));
    }
    let read = started.elapsed() / READS;
    println!(
        "fold: {:.1} ms; what he owes ({lines} lines): {:.3} ms per read",
        fold.as_secs_f64() * 1e3,
        read.as_secs_f64() * 1e3
    );
}
