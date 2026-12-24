//! How pages look: the language every page shares, the themes areas wear,
//! and the look each agent is given.
//!
//! **Concept.** Agents never style: a page is one free markdown body
//! ([`crate::body`]), and the face draws it in the language, in the task's
//! look ([`Look`]).
//!
//! **The language is the same on every page.** It is what Max learns once,
//! so that on any agent's page he knows where to look:
//! - Labels. Nothing names a part with a label: a heading states a fact
//!   or names what Max answers under it. No small labels above things, no
//!   cues to scroll, and no line about the page itself, such as whether it
//!   still holds.
//! - Faces. The theme's display face for headings and the window's
//!   titles; one reading face for prose; one UI face for small text and
//!   data; one mono face for literal text. Only the display face varies by
//!   theme.
//! - Sizes. Three, on one scale: a heading (22 px on a desktop, 20 on a
//!   phone), every level alike; reading (16.5, 16); small (14.5), for
//!   labels and data alike.
//! - Weights. Regular, and bold for the few words the agent marks as what
//!   Max must read first, at the theme's bold. Nothing is
//!   italic, since italic is harder for him to read.
//! - Measure and space. One column, at most 768 px with its padding, or
//!   the log's width when the page sits in the log; literal text too wide
//!   for it scrolls in its own frame. Space separates: 0.7 em after a
//!   paragraph, 0.9 em after a table or figure, and 1.5 em above a
//!   heading, so it opens a section.
//! - No cards. Nothing is boxed but literal text (code, a prepared call),
//!   on the theme's tint. Hairlines separate the rows of a table and
//!   nothing else.
//! - Nothing pressable is a pill: links, folds and live names each look
//!   like what they are.
//! - Marks. Filled is reached or true; hollow is not yet. Each state has
//!   one colour and one shape ([`Tone`]), the same on the page, the map
//!   and in figures. Lines say the same: solid exists, dashed
//!   will exist, dotted and struck goes away.
//! - Change. What changed since he last looked carries a bar in the left
//!   gutter. Nothing else uses the gutter.
//! - His words. Max's own words, wherever they appear, hang from a 2 px
//!   rule: orange while he drafts, the line colour once sent.
//! - One floating surface: a live name's popover, only while pointed at.
//!
//! **A theme is where Max is; an identity is who.** Any number of agents
//! wear one theme at once, each with its own painting of it, told apart by
//! colour as well as composition ([`Identity`]). A theme varies only its
//! ground, its palette and its display face, so it can't change what the
//! language means. What one must be, and how one is made: `docs/themes.md`.
//!
//! Serves: "we should have a design language for the text"; "the agent
//! shouldn't be in charge of the styling"; "less is more, okay? But more
//! content, less noise"; "easy for me to see whereabouts I'm at".

use serde::{Deserialize, Serialize};

use crate::id::TaskId;

/// The themes the harness gives areas, by name, in the order a
/// new area takes them when none is worn more recently than another. Each
/// is the page's `theme-<name>.js`.
pub const THEMES: &[&str] = &[
    "tussock",
    "harbour",
    "kauri",
    "paua",
    "marama",
    "puawai",
    "blueprint",
    "deco",
    "leadlight",
    "pixel",
    "marbled",
    "bauhaus",
    "engraving",
    "papercut",
    "illumination",
];

/// What a task wears: its theme, and who it is among the agents wearing it.
///
/// **Concept.** Given by the harness when the task starts, never chosen by
/// an agent, and fixed for the task's life, since an agent's look is how
/// Max finds it again. A new area (a task Max starts) is given the theme
/// no live area wears, or else the one worn least recently, so areas look
/// as unlike each other as the themes allow. Every task under it wears
/// the area's theme, with its own [`Identity`], so where Max is shows at a
/// glance and who is still its own. Only Max changes an area's theme, from
/// its page or the map, and its tasks redraw. A fork or a resume carries
/// its source's look. Folded from `TaskEvent::Looked`.
///
/// Serves: "every area can have some kind of like color or pattern, and
/// each agent within that can again have variant color and patterns, so
/// that it's easily visually distinguishable for me"; "agents don't
/// design their own themes. They only inform their own themes".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    /// One of [`THEMES`].
    pub theme: String,
    pub identity: Identity,
}

/// Who an agent is among the agents wearing its theme, as its painting
/// shows it.
///
/// **Concept.** Planned by the harness, not left to chance: with six
/// colours and four agents, a random pick gives two of them the same
/// colour 72% of the time. When a task is given its look, it takes the
/// lowest slot no live task wearing its theme holds, so the agents on the
/// map at once wear the slots the art agent made most distinct. Slots, not
/// a continuous range, because equal steps of hue don't look equally far
/// apart: the art agent checks each slot by eye against the others.
/// Past the theme's slots, slots repeat and the seed's composition tells
/// them apart. `root` and `line` place the task among its ancestors
/// wearing the same theme, for a ground whose picture nests: a Harbour
/// child's chart is a closer look at a region of its parent's, so who
/// started whom shows in the paintings.
///
/// Serves: "inner variation in colour and identity, not just layout, so
/// that individual agents within an area are distinguishable at a glance";
/// "the harness needs to plan those identities to separate them"; "making
/// successive subagents zoom in on ever more detailed regions"; "nod to
/// identity somehow incorporated too".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    /// Which of the theme's identities it wears.
    pub slot: u8,
    /// Whose id seeds the composition: the task's own, or for a resume its
    /// source's.
    pub seed: TaskId,
    /// The furthest ancestor reached through parents wearing the same
    /// theme: the task itself when it has none.
    pub root: TaskId,
    /// The child numbers from `root` down to the task, each its place among
    /// its siblings by creation; empty for `root` itself.
    pub line: Vec<u32>,
}

/// The state tones: whose move a thing is, the same colour and shape on
/// every page and the map, never a theme's, lightened only
/// to read on a dark ground.
///
/// **Concept.** One mark per state, told apart by shape as well as colour,
/// so it reads at a glance, in greyscale and to a colour-blind eye. A mark
/// read from a source that may be out of date is drawn faded. "Your move"
/// is the same orange whatever an agent wears.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tone {
    /// Max's move: an orange dot with a halo.
    Yours,
    /// An agent is on it: a half-filled blue dot, with a halo while it runs.
    Working,
    /// A person's or an outside party's move: a violet ring.
    Others,
    /// Done: a filled green dot.
    Done,
    /// Failing: a red diamond.
    Failed,
    /// Nobody's move yet, or not started: a dotted grey ring.
    Quiet,
}
