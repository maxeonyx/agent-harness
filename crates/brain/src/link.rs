//! The brain's side of its limbs' links: the substrate's [`LimbUp`] and
//! [`LimbDown`], as values over a channel for a limb on a thread of the
//! brain's process, and as JSON lines over the pipes of the `attach` child
//! that reaches a limb running on its own ([`crate::process`]).
//!
//! A limb says [`Hello`] first: which limb it is, the replica its records
//! are of, and its build. The brain ships it a whole view on every link, so
//! a limb outlives the brain that started it and serves the next.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::sync::mpsc::{self, Sender};
use std::thread;

use harness_core::limb::{Hello, LimbDown, LimbUp};
use harness_core::schema::Record;
use harness_face_web::Feed;
use harness_substrate::Up;
use serde_json::Value;

/// One connection, numbered by the brain so a stale one's end is told
/// from the current one's.
pub type Conn = u64;

/// How the brain ships one limb what it holds of the brain: a channel to
/// the limb's thread, or to the thread writing the limb's link. So a
/// slow or stuck limb never holds up the brain; what it has not read
/// waits in the channel. A link that has gone is noticed by its reader.
pub type Wire = Sender<LimbDown>;

/// What a link says to the brain.
pub enum Said {
    Joined(Hello, Wire),
    Record(Box<Record>),
    Left,
}

/// Follow one link: its hello, what it ships, until it closes. What the
/// brain ships it goes to `writer` from a thread of its own. What a running
/// call prints is no fact, so it goes straight to `feed`, and nothing that
/// prints wakes the brain's loop.
pub fn follow(
    conn: Conn,
    reader: impl Read,
    mut writer: impl Write + Send + 'static,
    feed: &Feed,
    said: &impl Fn(Conn, Said),
) -> io::Result<()> {
    let mut lines = BufReader::new(reader).lines();
    let Some(first) = lines.next() else {
        return Ok(());
    };
    let hello: Hello = serde_json::from_str(&first?).map_err(io::Error::other)?;
    let (wire, down) = mpsc::channel::<LimbDown>();
    thread::spawn(move || {
        for down in down {
            let mut line = serde_json::to_vec(&down).expect("a link value serialises");
            line.push(b'\n');
            if writer
                .write_all(&line)
                .and_then(|()| writer.flush())
                .is_err()
            {
                return;
            }
        }
    });
    said(conn, Said::Joined(hello, wire));
    for line in lines {
        let line = line?;
        match serde_json::from_str::<LimbUp>(&line) {
            Ok(Up::Record(record)) => said(conn, Said::Record(Box::new(record))),
            Ok(Up::Live(live)) => feed.push(live.live),
            // A limb states no want.
            Ok(Up::Want(want)) => match want.want {},
            // A later build's limb may say what this one has no word for,
            // and that is skipped. A record is not: the next would be taken
            // over the gap, and this one counted as in with it. The limb
            // sends it again on its next link.
            Err(e) => {
                let start: String = line.chars().take(200).collect();
                let other = serde_json::from_str::<Value>(&line)
                    .is_ok_and(|up| up.is_object() && up.get("Record").is_none());
                if !other {
                    return Err(io::Error::other(format!(
                        "a record from limb {} is unreadable ({e}), so the link ends: {start}",
                        hello.limb
                    )));
                }
                errln!(
                    "limb {} said something unreadable ({e}): {start}",
                    hello.limb
                );
            }
        }
    }
    Ok(())
}
