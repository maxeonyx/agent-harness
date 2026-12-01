//! Edge's profiles, as its `Local State` file lists them, and which one a
//! client's [`Hello::profile`](crate::Hello::profile) names.
//!
//! A profile's directory (`Default`, `Profile 1`) says nothing about whose
//! it is, and its name can collide with another's directory: on Max's PC
//! his own profile is named `Profile 1`, which is Kibra's directory. So a
//! client names a profile by its [`identity`](Profile::identity), and a name
//! that matches no profile, or more than one, is refused with the list of
//! those there are, never guessed.

use std::collections::BTreeMap;

use serde::Deserialize;

/// One Edge profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    /// Its directory under `User Data`, which Edge's own switches name.
    pub dir: String,
    /// Its name as Edge shows it.
    pub name: String,
    /// The account signed in to Edge in it, empty if none.
    pub email: String,
}

impl Profile {
    /// Who the profile belongs to: its signed-in account if it has one,
    /// else its name. What a [`Hello`](crate::Hello) names.
    pub fn identity(&self) -> &str {
        if self.email.is_empty() {
            &self.name
        } else {
            &self.email
        }
    }

    /// How [`Unavailable::NoProfile`](crate::Unavailable::NoProfile) lists
    /// it: `maxeonyx@gmail.com (Default)`.
    pub fn describe(&self) -> String {
        format!("{} ({})", self.identity(), self.dir)
    }
}

/// Reads the profiles from the text of `User Data\Local State`.
pub fn profiles(local_state: &str) -> Result<Vec<Profile>, String> {
    #[derive(Deserialize)]
    struct LocalState {
        profile: Section,
    }
    #[derive(Deserialize)]
    struct Section {
        info_cache: BTreeMap<String, Info>,
    }
    #[derive(Deserialize)]
    struct Info {
        #[serde(default)]
        name: String,
        #[serde(default)]
        user_name: String,
    }
    let state: LocalState = serde_json::from_str(local_state)
        .map_err(|e| format!("Edge's Local State has no profile list I can read: {e}"))?;
    Ok(state
        .profile
        .info_cache
        .into_iter()
        .map(|(dir, info)| Profile {
            dir,
            name: info.name,
            email: info.user_name,
        })
        .collect())
}

/// The one profile whose [`identity`](Profile::identity) is `wanted`, or
/// the descriptions of every profile, for
/// [`Unavailable::NoProfile`](crate::Unavailable::NoProfile).
pub fn resolve<'a>(profiles: &'a [Profile], wanted: &str) -> Result<&'a Profile, Vec<String>> {
    let mut matching = profiles.iter().filter(|p| p.identity() == wanted);
    match (matching.next(), matching.next()) {
        (Some(one), None) => Ok(one),
        _ => Err(profiles.iter().map(Profile::describe).collect()),
    }
}
