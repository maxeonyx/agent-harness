//! The fold of Max's attention, and the view of what he owes
//! ([`crate::attention`]): what [`Fact::Took`], [`Fact::Finished`], his
//! plan's facts ([`Plan`]) and agents' proposals of them make true now,
//! over the readings and chats that say what he owes.

use std::collections::BTreeMap;

use imbl::{OrdMap, OrdSet};

use super::{State, minted};
use crate::attention::{
    Became, Goal, GoalId, GoalOrder, LeftLine, Line, Offered, Owed, Owing, Place, Plan, Proposal,
    Subject,
};
use crate::delivery::Content;
use crate::fact::{Author, Fact, Rejected, Stated};
use crate::id::{TaskId, Timestamp};
use crate::outside::{Stale, Thing};
use crate::task::{Abandoner, Mode, Outcome, Task};

/// What the brain holds of Max's attention.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Attention {
    /// What he took last. Shown only while he still owes it.
    taken: Option<Owed>,
    /// When he last said each thing was done while its source could read
    /// it: the reading is still its check.
    said_done: OrdMap<Thing, Timestamp>,
    /// When he last let each thing go while its source could not read it
    /// (gone from it, or unreadable there): his word is its check, until
    /// the source reads it again.
    let_go: OrdMap<Thing, Timestamp>,
    /// Stopped chats he dismissed: when, and since when each had stopped.
    dismissed: OrdMap<TaskId, (Timestamp, Timestamp)>,
    goals: OrdMap<GoalId, Goal>,
    order: Option<GoalOrder>,
    serves: OrdMap<Owed, GoalId>,
    /// What each owed thing waits on.
    needs: OrdMap<Owed, OrdSet<Owed>>,
    /// Each agent's proposals about each subject that he has not declined,
    /// each with when it was made, oldest first: the last is open, each
    /// earlier one was replaced by the next, and is kept a day after that.
    proposals: OrdMap<(Subject, TaskId), Vec<(Proposal, Timestamp)>>,
    /// Chats that stopped while he and they were mid-conversation, and
    /// since when: each stays a line he owes until he dismisses it or the
    /// chat is live again.
    stopped: OrdMap<TaskId, Timestamp>,
}

impl State {
    /// Whether `by` may state this fact of his attention, or `None` if it
    /// is not one. What he takes, finishes, declines and plans comes only
    /// from him; an agent only proposes, through the brain. The retired
    /// attention facts pass as they did when they were stated, and fold to
    /// nothing, so a record holding one keeps the rest of what it says.
    pub(super) fn authorised_attention(by: &Author, fact: &Fact) -> Option<bool> {
        let max = matches!(by, Author::Max);
        Some(match fact {
            Fact::Took(_)
            | Fact::Finished(_)
            | Fact::Retracted(_)
            | Fact::Goal(_)
            | Fact::GoalOrder(_)
            | Fact::Serves(_)
            | Fact::Needs(_)
            | Fact::Declined(_)
            | Fact::Focus(_) => max,
            Fact::Proposed(_) => matches!(by, Author::Brain),
            Fact::Ranking(_) => matches!(by, Author::Max | Author::Brain),
            _ => return None,
        })
    }

    pub(super) fn fold_attention(&mut self, fact: &Fact, record: &Stated) -> Result<(), Rejected> {
        let now = record.at;
        match fact {
            Fact::Took(took) => {
                if self.owed(now).get(&took.owed).is_none() {
                    return Err(Rejected::NotOwed);
                }
                self.attention.taken = Some(took.owed.clone());
            }
            // Never refused for a thing: a word of his that does not apply
            // now (it left as he pressed) is kept, and the view decides when
            // it counts. Said of a line its source cannot read, it lets the
            // line go; else the reading stays its check.
            Fact::Finished(finished) => {
                let Owed::Thing(thing) = &finished.owed else {
                    return self.dismiss(&finished.owed, now);
                };
                let unread = (self.owed(now).get(&finished.owed))
                    .and_then(|line| line.known.as_ref()?.stale.as_ref())
                    .is_some_and(|stale| matches!(stale, Stale::Unread { .. }));
                let word = if unread {
                    &mut self.attention.let_go
                } else {
                    &mut self.attention.said_done
                };
                word.insert(thing.clone(), now);
                if self.attention.taken.as_ref() == Some(&finished.owed) {
                    self.attention.taken = None;
                }
            }
            // His word taken back: owed again as it was. Never refused.
            Fact::Retracted(finished) => match &finished.owed {
                Owed::Thing(thing) => {
                    self.attention.let_go.remove(thing);
                    self.attention.said_done.remove(thing);
                }
                Owed::Reply(task) => {
                    if let Some((_, since)) = self.attention.dismissed.remove(task)
                        && (self.tasks.get(task)).is_some_and(Task::is_done)
                    {
                        self.attention.stopped.insert(*task, since);
                    }
                }
                Owed::Piece(cut) => {
                    self.unfinish_piece(*cut);
                }
            },
            Fact::Goal(goal) => {
                if !self.goal_named(&goal.id) {
                    minted(goal.id.0, record)?;
                }
                self.attention.goals.insert(goal.id, goal.clone());
            }
            Fact::GoalOrder(order) => {
                distinct(order, |id| self.attention.goals.contains_key(id))?;
                self.attention.order = Some(order.clone());
            }
            Fact::Serves(serves) => match serves.goal {
                Some(goal) => {
                    if !self.attention.goals.contains_key(&goal) {
                        return Err(Rejected::Unknown);
                    }
                    self.attention.serves.insert(serves.owed.clone(), goal);
                }
                None => {
                    self.attention.serves.remove(&serves.owed);
                }
            },
            Fact::Needs(needs) => {
                let mut on = self
                    .attention
                    .needs
                    .get(&needs.owed)
                    .cloned()
                    .unwrap_or_default();
                if needs.holds {
                    if needs.on == needs.owed || self.waits_on(&needs.on, &needs.owed) {
                        return Err(Rejected::Cycle);
                    }
                    on.insert(needs.on.clone());
                } else {
                    on.remove(&needs.on);
                }
                self.attention.needs.insert(needs.owed.clone(), on);
            }
            Fact::Proposed(proposal) => {
                if !self.tasks.contains_key(&proposal.by) {
                    return Err(Rejected::Unknown);
                }
                if let Some(words) = proposal.words {
                    let delivered = self.deliveries.get(&words).ok_or(Rejected::Unknown)?;
                    let his = matches!(delivered.delivery.content, Content::Words(_));
                    if !his || delivered.delivery.to != proposal.by {
                        return Err(Rejected::Unheard);
                    }
                }
                match &proposal.plan {
                    Plan::Goal(goal) => {
                        if !self.goal_named(&goal.id) {
                            minted(goal.id.0, record)?;
                        }
                    }
                    Plan::GoalOrder(order) => {
                        if proposal.words.is_none() {
                            return Err(Rejected::Unheard);
                        }
                        distinct(order, |id| self.goal_named(id))?;
                    }
                    Plan::Serves(serves) => {
                        if serves.goal.is_some_and(|g| !self.goal_named(&g)) {
                            return Err(Rejected::Unknown);
                        }
                    }
                    Plan::Needs(needs) => {
                        if needs.on == needs.owed {
                            return Err(Rejected::Cycle);
                        }
                    }
                }
                let key = (proposal.plan.subject(), proposal.by);
                let mut kept = (self.attention.proposals.get(&key).cloned()).unwrap_or_default();
                // The same proposal again is no change.
                if kept.last().is_some_and(|(p, _)| p == proposal) {
                    return Ok(());
                }
                kept.push((proposal.clone(), now));
                // A replaced one is kept a day after its replacement.
                let since = Timestamp(now.0 - DAY);
                let replaced_at = |i: usize, kept: &[(Proposal, Timestamp)]| kept[i + 1].1;
                let keep_from = (0..kept.len() - 1)
                    .find(|&i| replaced_at(i, &kept) >= since)
                    .unwrap_or(kept.len() - 1);
                kept.drain(..keep_from);
                self.attention.proposals.insert(key, kept);
            }
            // He declines what he saw, and it never fails: an open proposal
            // of exactly this plan goes with its history; a replaced one of
            // it goes alone, and its replacement stays open for him to see.
            Fact::Declined(plan) => {
                let proposals = &mut self.attention.proposals;
                let keys: Vec<_> = proposals.keys().cloned().collect();
                for key in keys {
                    let Some(kept) = proposals.get(&key) else {
                        continue;
                    };
                    if kept.last().is_some_and(|(p, _)| &p.plan == plan) {
                        proposals.remove(&key);
                    } else if kept.iter().any(|(p, _)| &p.plan == plan) {
                        let rest = (kept.iter())
                            .filter(|(p, _)| &p.plan != plan)
                            .cloned()
                            .collect();
                        proposals.insert(key, rest);
                    }
                }
            }
            Fact::Ranking(_) | Fact::Focus(_) => {}
            _ => unreachable!("fold_attention is given only attention's facts"),
        }
        Ok(())
    }

    /// He dismisses a chat that stopped mid-conversation: refused for any
    /// other reply, whose check is his words reaching it.
    fn dismiss(&mut self, owed: &Owed, now: Timestamp) -> Result<(), Rejected> {
        let task = match owed {
            Owed::Reply(task) => task,
            Owed::Piece(cut) => {
                self.finish_piece(*cut, now)?;
                if self.attention.taken.as_ref() == Some(owed) {
                    self.attention.taken = None;
                }
                return Ok(());
            }
            Owed::Thing(_) => return Err(Rejected::NotOwed),
        };
        if !(self.tasks.get(task)).is_some_and(Task::is_done) {
            return Err(Rejected::NotOwed);
        }
        let since = self
            .attention
            .stopped
            .remove(task)
            .ok_or(Rejected::NotOwed)?;
        self.attention.dismissed.insert(*task, (now, since));
        if self.attention.taken.as_ref() == Some(owed) {
            self.attention.taken = None;
        }
        Ok(())
    }

    /// A task changes to `new`, from a task that was `done`, owed him a
    /// word since `owed`, and was `closing` (he marked it done). A chat
    /// that ends by itself while it owed him a word or faced him (it
    /// failed, its owner stopped it, it finished) stays owed: what was
    /// between them did not end. One he closed, by Done or by stopping it,
    /// ends with it. One that is live again owes him by its own state.
    pub(super) fn chat_changed(
        &mut self,
        done: bool,
        owed: Option<Timestamp>,
        closing: bool,
        new: &Task,
    ) {
        if !new.is_done() {
            self.attention.stopped.remove(&new.id);
            self.attention.dismissed.remove(&new.id);
            return;
        }
        let his = closing
            || matches!(
                new.outcome(),
                Some(Outcome::Abandoned {
                    by: Abandoner::Max,
                    ..
                })
            );
        if !done && !his && (owed.is_some() || new.mode == Mode::UserFacing) {
            let since = owed.unwrap_or(new.since);
            self.attention.stopped.insert(new.id, since);
        }
    }

    /// Whether a goal id is his, or one a proposal of an agent's named.
    fn goal_named(&self, id: &GoalId) -> bool {
        self.attention.goals.contains_key(id)
            || (self.attention.proposals.keys()).any(|(s, _)| s == &Subject::Goal(*id))
    }

    /// The proposals he has not declined, oldest first, with what became
    /// of each: open while it would change something if he accepted it,
    /// replaced by its agent's newer one (kept a day), or about a thing he
    /// no longer owes. One he has made so himself is not listed.
    pub fn proposals(&self, now: Timestamp) -> Vec<Offered<'_>> {
        let a = &self.attention;
        let owing = self.owed(now);
        let owed = |o: &Owed| owing.get(o).is_some();
        let holds = |plan: &Plan| match plan {
            Plan::Goal(goal) => a.goals.get(&goal.id) == Some(goal),
            Plan::GoalOrder(order) => a.order.as_ref() == Some(order),
            Plan::Serves(serves) => a.serves.get(&serves.owed).copied() == serves.goal,
            Plan::Needs(needs) => {
                let on = a.needs.get(&needs.owed);
                on.is_some_and(|on| on.contains(&needs.on)) == needs.holds
            }
        };
        let mut listed = Vec::new();
        for kept in a.proposals.values() {
            for (i, (proposal, at)) in kept.iter().enumerate() {
                let about = match &proposal.plan {
                    Plan::Serves(serves) => Some(&serves.owed),
                    Plan::Needs(needs) => Some(&needs.owed),
                    Plan::Goal(_) | Plan::GoalOrder(_) => None,
                };
                let became = match kept.get(i + 1) {
                    Some((_, then)) if then.0 < now.0 - DAY => continue,
                    Some((_, then)) => Some(Became::Replaced(*then)),
                    None if about.is_some_and(|o| !owed(o)) => Some(Became::NotOwed),
                    None if holds(&proposal.plan) => continue,
                    None => None,
                };
                listed.push(Offered {
                    proposal,
                    at: *at,
                    became,
                });
            }
        }
        listed.sort_by_key(|o| o.at);
        listed
    }

    /// Whether `from` waits on `to`, directly or through others.
    fn waits_on(&self, from: &Owed, to: &Owed) -> bool {
        let mut seen = OrdSet::new();
        let mut next = vec![from.clone()];
        while let Some(at) = next.pop() {
            if &at == to {
                return true;
            }
            if seen.insert(at.clone()).is_none() {
                next.extend(self.attention.needs.get(&at).into_iter().flatten().cloned());
            }
        }
        false
    }

    /// Everything Max owes at `now`, in order.
    ///
    /// An outside thing is his while its newest reading has not ended and
    /// says it is his move at `now`. A reading about another thing stands
    /// for that thing until the harness holds a reading of its own. A chat
    /// is his while it owes him a word. Each takes its [`Place`]: a person
    /// waiting on him by name first, then the place of the highest goal in
    /// his order it serves, then the rest; a thing others wait on takes the
    /// best place of what waits on it; within a place, oldest first.
    pub fn owed(&self, now: Timestamp) -> Owing {
        let mut lines: BTreeMap<Owed, Line> = BTreeMap::new();
        let mut let_go = Vec::new();
        let day_ago = Timestamp(now.0 - DAY);
        for thing in self.things() {
            let Some(known) = self.known(thing, now) else {
                continue;
            };
            let says = &known.says;
            if !says.his_at(now) {
                continue;
            }
            let key = match &says.about {
                Some(about) if about != thing && self.known(about, now).is_some() => continue,
                Some(about) => about.clone(),
                None => thing.clone(),
            };
            let entered = (says.since.or(known.changed_at)).unwrap_or(known.first_read);
            // Gone from its source, or not readable there: where nothing
            // can be read, his word is its check. Read again, it is back.
            let word = self.attention.let_go.get(&key).copied();
            let unread = match &known.stale {
                Some(Stale::Unread { since, .. }) => Some(*since),
                _ => None,
            };
            if let (Some(at), Some(since)) = (word, unread)
                && at >= since
            {
                if at >= day_ago {
                    let_go.push(LeftLine {
                        owed: Owed::Thing(key),
                        title: says.title.clone(),
                        at,
                        known: Some(known.clone()),
                        let_go: true,
                    });
                }
                continue;
            }
            let back = word
                .filter(|_| unread.is_none())
                .map(|at| known.back.unwrap_or(at));
            let owed = Owed::Thing(key);
            if lines.get(&owed).is_some_and(|l| l.entered <= entered) {
                continue;
            }
            let line = Line {
                title: says.title.clone(),
                place: Place::Unplaced,
                entered,
                waits: says.waits.clone(),
                known: Some(known.clone()),
                said_done: None,
                needs: Vec::new(),
                serves: None,
                stopped: None,
                back,
                owed: owed.clone(),
            };
            lines.insert(owed, line);
        }
        let stopped = (self.attention.stopped.iter())
            .filter_map(|(id, since)| self.tasks.get(id).map(|t| (t, *since, Some(t.since))));
        let live = (self.live()).filter_map(|t| Some((t, t.owed_since()?, None)));
        for (task, entered, stopped) in live.chain(stopped) {
            let owed = Owed::Reply(task.id);
            let line = Line {
                title: task.name.clone(),
                place: Place::Unplaced,
                entered,
                waits: Vec::new(),
                known: None,
                said_done: None,
                needs: Vec::new(),
                serves: None,
                stopped,
                back: None,
                owed: owed.clone(),
            };
            lines.insert(owed, line);
        }
        for piece in self.kept() {
            let owed = Owed::Piece(piece.id);
            let line = Line {
                title: piece.cut.about.clone(),
                place: Place::Unplaced,
                entered: piece.changed,
                waits: Vec::new(),
                known: None,
                said_done: None,
                needs: Vec::new(),
                serves: None,
                stopped: None,
                back: None,
                owed: owed.clone(),
            };
            lines.insert(owed, line);
        }
        let order = self.attention.order.as_ref();
        let position = |goal: &GoalId| {
            let placed = self
                .attention
                .goals
                .get(goal)
                .is_some_and(|g| !g.dropped && g.kind == crate::attention::Aim::Goal);
            let at = order?.order.iter().position(|g| g == goal)?;
            placed.then_some(at as u32)
        };
        for line in lines.values_mut() {
            if let Owed::Thing(thing) = &line.owed {
                line.said_done =
                    (self.attention.said_done.get(thing).copied()).filter(|at| *at >= line.entered);
            }
            let on = self.attention.needs.get(&line.owed).into_iter().flatten();
            line.needs = on.filter(|on| !self.done(on, now)).cloned().collect();
            line.serves = self.attention.serves.get(&line.owed).copied();
            let unread = matches!(
                line.known.as_ref().and_then(|k| k.stale.as_ref()),
                Some(Stale::Unread { .. })
            );
            line.place = if !line.waits.is_empty() {
                Place::Person
            } else if unread {
                Place::Unplaced
            } else {
                match line.serves.as_ref().and_then(position) {
                    Some(at) => Place::Goal(at),
                    None => Place::Unplaced,
                }
            };
        }
        // A thing others wait on takes the best place of what waits on it.
        // Places only rise and the edges hold no cycle, so this ends.
        loop {
            let lifts: Vec<(Owed, Place)> = (lines.values())
                .flat_map(|l| l.needs.iter().map(move |on| (on.clone(), l.place)))
                .filter(|(on, place)| lines.get(on).is_some_and(|p| p.place > *place))
                .collect();
            if lifts.is_empty() {
                break;
            }
            for (on, place) in lifts {
                if let Some(line) = lines.get_mut(&on) {
                    line.place = line.place.min(place);
                }
            }
        }
        let dismissed = (self.attention.dismissed.iter())
            .filter(|(_, (at, _))| *at >= day_ago)
            .filter_map(|(id, (at, _))| {
                Some(LeftLine {
                    owed: Owed::Reply(*id),
                    title: self.tasks.get(id)?.name.clone(),
                    at: *at,
                    known: None,
                    let_go: true,
                })
            });
        let mut left = self.taken_off(now, &lines);
        left.extend(let_go.into_iter().chain(dismissed));
        left.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.owed.cmp(&b.owed)));
        let mut seen = OrdSet::new();
        left.retain(|l| seen.insert(l.owed.clone()).is_none());
        let mut lines: Vec<Line> = lines.into_values().collect();
        lines.sort_by(|a, b| a.key().cmp(&b.key()));
        let taken = (self.attention.taken.clone())
            .filter(|t| lines.iter().any(|l| &l.owed == t) || left.iter().any(|l| &l.owed == t));
        Owing {
            lines,
            left,
            taken,
            ordered: order.is_some(),
        }
    }

    /// What readings took off his list in the last day and he does not owe
    /// again, keyed as his lines are.
    fn taken_off(&self, now: Timestamp, lines: &BTreeMap<Owed, Line>) -> Vec<LeftLine> {
        let mut left = Vec::new();
        for thing in self.things() {
            let Some(known) = self.known(thing, now) else {
                continue;
            };
            let Some(at) = known.left.filter(|at| at.0 >= now.0 - DAY) else {
                continue;
            };
            let key = match &known.says.about {
                Some(about) if about != thing && self.known(about, now).is_some() => continue,
                Some(about) => about.clone(),
                None => thing.clone(),
            };
            let owed = Owed::Thing(key);
            if lines.contains_key(&owed) {
                continue;
            }
            left.push(LeftLine {
                owed,
                title: known.says.title.clone(),
                at,
                known: Some(known),
                let_go: false,
            });
        }
        left
    }

    /// Whether what an owed thing waits on is done: an outside thing whose
    /// reading has ended, or a chat that owes him nothing now. One the
    /// harness has never read is not done.
    fn done(&self, owed: &Owed, now: Timestamp) -> bool {
        match owed {
            Owed::Thing(thing) => (self.known(thing, now)).is_some_and(|k| k.says.ended.is_some()),
            Owed::Reply(task) => (self.tasks.get(task)).is_none_or(|t| t.owed_since().is_none()),
            Owed::Piece(cut) => self.kept().all(|p| p.id != *cut),
        }
    }

    /// Max's goals and values, his order first, then the rest by id.
    pub fn goals(&self) -> Vec<&Goal> {
        let mut goals: Vec<&Goal> = Vec::new();
        for id in self.attention.order.iter().flat_map(|o| &o.order) {
            goals.extend(self.attention.goals.get(id));
        }
        let rest = (self.attention.goals.values()).filter(|g| !goals.iter().any(|o| o.id == g.id));
        goals.extend(rest.collect::<Vec<_>>());
        goals
    }

    /// His newest goal order.
    pub fn goal_order(&self) -> Option<&GoalOrder> {
        self.attention.order.as_ref()
    }
}

const DAY: i64 = 86_400_000;

/// An order names only goals `known` knows, each once.
fn distinct(order: &GoalOrder, known: impl Fn(&GoalId) -> bool) -> Result<(), Rejected> {
    let mut seen = OrdSet::new();
    for id in &order.order {
        if !known(id) || seen.insert(*id).is_some() {
            return Err(Rejected::Unknown);
        }
    }
    Ok(())
}
