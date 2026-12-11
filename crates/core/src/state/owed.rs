//! The fold of Max's attention, and the view of what he owes
//! ([`crate::attention`]): what [`Fact::Took`], [`Fact::Finished`], his
//! plan's facts ([`Plan`]) and agents' proposals of them make true now,
//! over the readings and chats that say what he owes.

use std::collections::BTreeMap;

use imbl::{OrdMap, OrdSet};

use super::{State, minted};
use crate::attention::{
    Goal, GoalId, GoalOrder, Line, Owed, Owing, Place, Plan, Proposal, Subject,
};
use crate::delivery::Content;
use crate::fact::{Author, Fact, Rejected, Stated};
use crate::id::Timestamp;
use crate::outside::{Party, Thing};

/// What the brain holds of Max's attention.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Attention {
    /// What he took last. Shown only while he still owes it.
    taken: Option<Owed>,
    /// When he last said each thing was done.
    said_done: OrdMap<Thing, Timestamp>,
    goals: OrdMap<GoalId, Goal>,
    order: Option<GoalOrder>,
    serves: OrdMap<Owed, GoalId>,
    /// What each owed thing waits on.
    needs: OrdMap<Owed, OrdSet<Owed>>,
    /// The newest proposal about each subject he has not declined, and
    /// when it was made.
    proposals: OrdMap<Subject, (Proposal, Timestamp)>,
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
            Fact::Finished(finished) => {
                let Owed::Thing(thing) = &finished.owed else {
                    return Err(Rejected::NotOwed);
                };
                if self.owed(now).get(&finished.owed).is_none() {
                    return Err(Rejected::NotOwed);
                }
                self.attention.said_done.insert(thing.clone(), now);
                if self.attention.taken.as_ref() == Some(&finished.owed) {
                    self.attention.taken = None;
                }
            }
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
                let subject = proposal.plan.subject();
                (self.attention.proposals).insert(subject, (proposal.clone(), now));
            }
            Fact::Declined(plan) => {
                let subject = plan.subject();
                match self.attention.proposals.get(&subject) {
                    Some((proposal, _)) if &proposal.plan == plan => {
                        self.attention.proposals.remove(&subject);
                    }
                    _ => return Err(Rejected::Unknown),
                }
            }
            Fact::Ranking(_) | Fact::Focus(_) => {}
            _ => unreachable!("fold_attention is given only attention's facts"),
        }
        Ok(())
    }

    /// Whether a goal id is his, or one a proposal of an agent's named.
    fn goal_named(&self, id: &GoalId) -> bool {
        self.attention.goals.contains_key(id)
            || (self.attention.proposals).contains_key(&Subject::Goal(*id))
    }

    /// The proposals he has not declined that would change something if
    /// he accepted them, oldest first, with when each was made.
    pub fn proposals(&self) -> Vec<(&Proposal, Timestamp)> {
        let a = &self.attention;
        let mut open: Vec<(&Proposal, Timestamp)> = (a.proposals.values())
            .filter(|(p, _)| match &p.plan {
                Plan::Goal(goal) => a.goals.get(&goal.id) != Some(goal),
                Plan::GoalOrder(order) => a.order.as_ref() != Some(order),
                Plan::Serves(serves) => a.serves.get(&serves.owed).copied() != serves.goal,
                Plan::Needs(needs) => {
                    let holds = a
                        .needs
                        .get(&needs.owed)
                        .is_some_and(|on| on.contains(&needs.on));
                    holds != needs.holds
                }
            })
            .map(|(p, at)| (p, *at))
            .collect();
        open.sort_by_key(|(_, at)| *at);
        open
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
        for thing in self.things() {
            let Some(known) = self.known(thing, now) else {
                continue;
            };
            let says = &known.says;
            if says.ended.is_some() || says.whose_at(now) != Party::Max {
                continue;
            }
            let key = match &says.about {
                Some(about) if about != thing && self.known(about, now).is_some() => continue,
                Some(about) => about.clone(),
                None => thing.clone(),
            };
            let entered = (says.since.or(known.changed_at)).unwrap_or(known.read_at);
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
                owed: owed.clone(),
            };
            lines.insert(owed, line);
        }
        for task in self.live() {
            let Some(entered) = task.owed_since() else {
                continue;
            };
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
            line.place = if !line.waits.is_empty() {
                Place::Person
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
        let mut lines: Vec<Line> = lines.into_values().collect();
        lines.sort_by(|a, b| a.key().cmp(&b.key()));
        let taken = (self.attention.taken.clone()).filter(|t| lines.iter().any(|l| &l.owed == t));
        Owing {
            lines,
            taken,
            ordered: order.is_some(),
        }
    }

    /// Whether what an owed thing waits on is done: an outside thing whose
    /// reading has ended, or a chat that owes him nothing now. One the
    /// harness has never read is not done.
    fn done(&self, owed: &Owed, now: Timestamp) -> bool {
        match owed {
            Owed::Thing(thing) => (self.known(thing, now)).is_some_and(|k| k.says.ended.is_some()),
            Owed::Reply(task) => (self.tasks.get(task)).is_none_or(|t| t.owed_since().is_none()),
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
