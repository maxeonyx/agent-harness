//! The desktop on Windows itself, beside Max's Edge. Its data directory is
//! watched for changes, and looked at every [`LOOK_EVERY`] for what no file
//! shows: whether an `msedge.exe` runs in this session, and whether
//! something takes TCP connections at the port it wrote.

use std::io;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use super::{allow, build, edge, raise};
use crate::everyday::Desktop;

/// How often the keeper looks at Edge when nothing in `User Data` changed.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// How long Max must have left his keyboard and mouse alone before a new
/// build takes over, since its connection raises Edge's Allow dialog.
const IDLE_BEFORE_HAND_OVER: Duration = Duration::from_secs(5 * 60);

pub struct Windows {
    user_data: PathBuf,
}

impl Windows {
    pub fn new() -> Result<Windows, String> {
        Ok(Windows {
            user_data: edge::user_data()?,
        })
    }
}

impl Desktop for Windows {
    fn user_data(&self) -> &Path {
        &self.user_data
    }

    fn running(&self) -> bool {
        edge::running()
    }

    fn listening(&self, host: &str) -> bool {
        host.parse::<SocketAddr>()
            .is_ok_and(|at| TcpStream::connect_timeout(&at, LOOK_EVERY).is_ok())
    }

    fn watch(&self, look: &dyn Fn()) -> String {
        edge::watch(&self.user_data, LOOK_EVERY, look)
    }

    fn launch(&self, window_in: Option<&str>) -> Result<(), String> {
        edge::launch(window_in)
    }

    fn dial(&self, host: &str) -> io::Result<TcpStream> {
        TcpStream::connect(host)
    }

    fn allow(&self) -> Result<(), String> {
        let before = allow::foreground();
        match allow::click_allow(crate::PATIENCE) {
            Ok(dialog) => {
                eprintln!(
                    "clicked Allow on {dialog:?}; foreground was {before}, now {}",
                    allow::foreground()
                );
                Ok(())
            }
            Err(not) => {
                eprintln!(
                    "did not click Allow: {}; Edge's windows:\n{}",
                    not.why, not.tree
                );
                Err(not.why)
            }
        }
    }

    fn raise(&self, title: &str) -> String {
        raise::raise(title)
    }

    fn hand_over(&self) -> String {
        build::tidy();
        loop {
            thread::sleep(Duration::from_secs(30));
            let idle = build::idle();
            if build::successor().is_none() || idle < IDLE_BEFORE_HAND_OVER {
                continue;
            }
            match build::hand_over(&["keep"]) {
                Ok(()) => {
                    return format!(
                        "handed over to a new build, Max idle for {}s",
                        idle.as_secs()
                    );
                }
                Err(e) => {
                    eprintln!("could not hand over to the new build: {e}");
                    thread::sleep(IDLE_BEFORE_HAND_OVER);
                }
            }
        }
    }
}
