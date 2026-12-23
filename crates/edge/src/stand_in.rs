//! The keeper's platform anywhere, standing in for Max's Edge so the keeper
//! can be tried: a browser that already runs, and in it two browser contexts
//! of the keeper's own for his and Kibra's profiles, which go when its
//! connection does. The browser may have others' tabs in it, which no client
//! sees. There is no Allow prompt to click.

use std::net::TcpStream;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use serde_json::{Value as Json, json};

use crate::browser::Browser;
use crate::platform::{NewTab, Platform, Profile, Sighting};

/// The stand-in profiles: identity, directory and name of each, given a
/// browser context in that order.
const PROFILES: [(&str, &str, &str); 2] = [
    ("maxeonyx@gmail.com", "Default", "Max"),
    ("Kibra", "Profile 1", "Kibra"),
];

/// The browser at the websocket `url`.
pub struct StandIn {
    url: String,
    /// The contexts it made for [`PROFILES`], in their order.
    contexts: Mutex<Vec<String>>,
}

impl StandIn {
    pub fn new(url: String) -> StandIn {
        StandIn {
            url,
            contexts: Mutex::default(),
        }
    }

    fn sighting(&self) -> Sighting {
        let host = self.url.trim_start_matches("ws://").split('/').next();
        match TcpStream::connect(host.unwrap_or_default()) {
            Ok(_) => Sighting::Listening(self.url.clone()),
            Err(_) => Sighting::NotRunning,
        }
    }
}

impl Platform for StandIn {
    fn watch(&self, seen: &dyn Fn(Sighting)) -> String {
        loop {
            seen(self.sighting());
            thread::sleep(Duration::from_secs(1));
        }
    }

    fn start(&self) -> Result<(), String> {
        Err(format!("nothing answers at {}", self.url))
    }

    fn allow(&self) -> Result<(), String> {
        Ok(())
    }

    fn open_tab(&self, browser: &Browser, profile: &Profile, url: &str) -> Result<NewTab, String> {
        let made = browser.call(
            "Target.createTarget",
            json!({ "url": url, "browserContextId": profile.context, "background": true }),
        )?;
        let target = made["targetId"]
            .as_str()
            .ok_or("Target.createTarget named no targetId")?;
        Ok(NewTab {
            target: target.to_string(),
            context: profile.context.clone(),
        })
    }

    fn is_own(&self, _: &Json) -> bool {
        false
    }

    fn raise(&self, title: &str) -> String {
        format!("the stand-in has no windows to raise for {title:?}")
    }

    fn hand_over(&self) -> String {
        // The stand-in is never replaced while it runs.
        loop {
            thread::park();
        }
    }

    fn profiles(&self, browser: &Browser, _: &[String]) -> Result<Vec<Profile>, String> {
        let listed = browser.call("Target.getBrowserContexts", json!({}))?;
        let there = listed["browserContextIds"].as_array();
        let mut contexts = (self.contexts.lock()).unwrap_or_else(PoisonError::into_inner);
        contexts.retain(|id| there.is_some_and(|there| there.contains(&json!(id))));
        while contexts.len() < PROFILES.len() {
            let made = browser.call(
                "Target.createBrowserContext",
                json!({ "disposeOnDetach": true }),
            )?;
            let id = made["browserContextId"]
                .as_str()
                .ok_or("Target.createBrowserContext named no browserContextId")?;
            contexts.push(id.to_string());
        }
        Ok(PROFILES
            .iter()
            .zip(contexts.iter().cloned())
            .map(|((identity, dir, name), context)| Profile {
                identity: identity.to_string(),
                dir: dir.to_string(),
                name: name.to_string(),
                context,
            })
            .collect())
    }
}
