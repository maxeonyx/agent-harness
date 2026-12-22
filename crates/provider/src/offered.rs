//! The models on offer, as everything that lists or names one reads them.

use std::sync::{Arc, RwLock, mpsc};
use std::thread;
use std::time::Duration;

use harness_runtime::Cancel;

use crate::{Client, Model, scripted};

/// How long a launch waits for the provider's list: it serves without one
/// when the machine has no network yet.
const LAUNCH: Duration = Duration::from_secs(10);
/// How often the provider is asked again until it answers.
const AGAIN: Duration = Duration::from_secs(15);

/// The models on offer, newest first: only the [scripted](scripted) one
/// until the provider has listed its own. Clones share it.
#[derive(Clone, Debug)]
pub struct Offered(Arc<RwLock<Vec<Model>>>);

impl Default for Offered {
    fn default() -> Offered {
        Offered(Arc::new(RwLock::new(vec![scripted()])))
    }
}

impl Offered {
    /// Ask for the list ([`Client::models`]) on a thread of its own until
    /// the provider gives it, returning with it or after [`LAUNCH`]. The
    /// first failure is told to `trouble`.
    pub fn read(client: &Arc<Client>, trouble: impl FnOnce(String)) -> Offered {
        let offered = Offered::default();
        let (client, learnt) = (Arc::clone(client), offered.clone());
        let (tell, told) = mpsc::channel();
        thread::spawn(move || {
            loop {
                match client.models(&Cancel::new()) {
                    Ok(models) => {
                        *learnt.0.write().unwrap_or_else(|e| e.into_inner()) = models;
                        let _ = tell.send(None);
                        return;
                    }
                    Err(why) => {
                        let _ = tell.send(Some(why));
                    }
                }
                thread::sleep(AGAIN);
            }
        });
        if let Some(why) = (told.recv_timeout(LAUNCH))
            .unwrap_or_else(|_| Some(format!("no answer in {}s", LAUNCH.as_secs())))
        {
            trouble(why);
        }
        offered
    }

    /// The models on offer now.
    pub fn now(&self) -> Vec<Model> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
}
