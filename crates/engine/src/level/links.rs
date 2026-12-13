//! Resource links: where leveling finds that one activity hands a resource
//! on to another (`docs/rules/TF-043-resource-leveling.md`, item 22).
//!
//! When a resource delays an activity's start, each placed activity that
//! stopped using the resource by then is moved one working minute later in
//! turn. One whose move leaves the delayed activity without room is a
//! hand-off, and gets a finish-to-start link to it.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use super::{Dates, Places, Setup, Unit, Users, mover};
use crate::EngineError;
use crate::level::capacity::{NONE, Pool, Profile, demand, rounded, within};
use crate::level::{ResourceLink, ResourceLinkSource};
use totalfloat_calendar::WorkCalendar;
use totalfloat_model::{Date, DateTime, Minutes, ResourceId};

/// The relationships of the projects leveled together and the resource links
/// found so far, as one graph, so a link that would close a loop is found
/// before it is added (item 22). Nodes are activities, numbered unit by
/// unit.
pub(super) struct LinkGraph {
    /// The first node of each unit.
    offsets: Vec<usize>,
    successors: Vec<Vec<usize>>,
    predecessors: Vec<Vec<usize>>,
    /// Each node's place in an order every link runs forward in, kept as
    /// links are added. `None` if the relationships loop, which only links
    /// into work with a mandatory date between projects can do; every search
    /// then runs over the whole graph.
    order: Option<Vec<usize>>,
}

impl LinkGraph {
    /// The graph of the relationships among `units` that the passes use,
    /// `cross` holding the links between projects.
    pub fn new(
        units: &[Unit<'_, '_>],
        cross: &BTreeMap<(usize, usize), Vec<(usize, usize)>>,
    ) -> Self {
        let mut offsets = Vec::with_capacity(units.len());
        let mut count = 0;
        for unit in units {
            offsets.push(count);
            count += unit.ctx.graph.activities.len();
        }
        let mut graph = Self {
            offsets,
            successors: vec![Vec::new(); count],
            predecessors: vec![Vec::new(); count],
            order: None,
        };
        for (u, unit) in units.iter().enumerate() {
            let ctx = &unit.ctx;
            for (e, &(a, b)) in ctx.graph.ends.iter().enumerate() {
                if ctx.link_applies(e) {
                    graph.join(graph.node((u, a)), graph.node((u, b)));
                }
            }
        }
        for (&from, to) in cross {
            for &to in to {
                graph.join(graph.node(from), graph.node(to));
            }
        }
        graph.order = graph.sorted();
        graph
    }

    /// Every activity, by unit and graph index, each after every activity it
    /// links to, leaving out links from activities `cut` picks, if the links
    /// left don't loop.
    pub fn backward(&self, cut: impl Fn((usize, usize)) -> bool) -> Option<Vec<(usize, usize)>> {
        let count = self.successors.len();
        let place = |n: usize| {
            let u = self.offsets.partition_point(|&o| o <= n) - 1;
            (u, n - self.offsets[u])
        };
        let cut: Vec<bool> = (0..count).map(|n| cut(place(n))).collect();
        let mut waiting: Vec<usize> = (0..count)
            .map(|n| if cut[n] { 0 } else { self.successors[n].len() })
            .collect();
        let mut ready: Vec<usize> = (0..count).rev().filter(|&n| waiting[n] == 0).collect();
        let mut order = Vec::with_capacity(count);
        while let Some(n) = ready.pop() {
            order.push(place(n));
            for &p in &self.predecessors[n] {
                if !cut[p] {
                    waiting[p] -= 1;
                    if waiting[p] == 0 {
                        ready.push(p);
                    }
                }
            }
        }
        (order.len() == count).then_some(order)
    }

    /// Puts the nodes in a new order every link runs forward in, the lowest
    /// `key` first wherever the links allow, then the lowest node. Links
    /// added later that run forward in `key` then mostly run forward in
    /// the order already, and need no reordering (TF-043, item 24). Which
    /// links close a loop doesn't depend on the order. Nothing changes if
    /// the links loop.
    pub fn reorder<K: Ord>(&mut self, key: impl Fn((usize, usize)) -> K) {
        if self.order.is_none() {
            return;
        }
        let count = self.successors.len();
        let place = |n: usize| {
            let u = self.offsets.partition_point(|&o| o <= n) - 1;
            (u, n - self.offsets[u])
        };
        let keys: Vec<K> = (0..count).map(|n| key(place(n))).collect();
        let mut waiting: Vec<usize> = self.predecessors.iter().map(Vec::len).collect();
        let mut ready: BinaryHeap<Reverse<(&K, usize)>> = (0..count)
            .filter(|&n| waiting[n] == 0)
            .map(|n| Reverse((&keys[n], n)))
            .collect();
        let mut order = vec![0; count];
        let mut next = 0;
        while let Some(Reverse((_, n))) = ready.pop() {
            order[n] = next;
            next += 1;
            for &s in &self.successors[n] {
                waiting[s] -= 1;
                if waiting[s] == 0 {
                    ready.push(Reverse((&keys[s], s)));
                }
            }
        }
        if next == count {
            self.order = Some(order);
        }
    }

    /// The node of activity `i` of unit `u`.
    pub fn node(&self, (u, i): (usize, usize)) -> usize {
        self.offsets[u] + i
    }

    fn join(&mut self, from: usize, to: usize) {
        self.successors[from].push(to);
        self.predecessors[to].push(from);
    }

    /// A place for each node in an order every link runs forward in, if
    /// there is one.
    fn sorted(&self) -> Option<Vec<usize>> {
        let count = self.successors.len();
        let mut waiting: Vec<usize> = self.predecessors.iter().map(Vec::len).collect();
        let mut ready: Vec<usize> = (0..count).filter(|&n| waiting[n] == 0).collect();
        let mut order = vec![0; count];
        let mut next = 0;
        while let Some(n) = ready.pop() {
            order[n] = next;
            next += 1;
            for &s in &self.successors[n] {
                waiting[s] -= 1;
                if waiting[s] == 0 {
                    ready.push(s);
                }
            }
        }
        (next == count).then_some(order)
    }

    /// Whether a link from `from` to `to` would close a loop: whether `to`
    /// already leads to `from`.
    pub fn closes_loop(&self, from: usize, to: usize) -> bool {
        if from == to {
            return true;
        }
        let ceiling = self.order.as_ref().map(|order| order[from]);
        if let (Some(order), Some(ceiling)) = (&self.order, ceiling)
            && order[to] > ceiling
        {
            return false;
        }
        let reached = self.reach(to, true, |n| {
            self.order
                .as_ref()
                .zip(ceiling)
                .is_none_or(|(order, ceiling)| order[n] <= ceiling)
        });
        reached.contains(&from)
    }

    /// The nodes reached from `start` along links, or against them when not
    /// `forward`, through nodes `within` allows.
    fn reach(&self, start: usize, forward: bool, within: impl Fn(usize) -> bool) -> Vec<usize> {
        let links = if forward {
            &self.successors
        } else {
            &self.predecessors
        };
        let mut seen = BTreeSet::from([start]);
        let mut stack = vec![start];
        let mut reached = vec![start];
        while let Some(n) = stack.pop() {
            for &m in &links[n] {
                if within(m) && seen.insert(m) {
                    stack.push(m);
                    reached.push(m);
                }
            }
        }
        reached
    }

    /// Adds a link from `from` to `to`, which [`Self::closes_loop`] has
    /// cleared, and reorders the nodes between them so every link still
    /// runs forward (Pearce and Kelly's dynamic topological order).
    pub fn add(&mut self, from: usize, to: usize) {
        self.join(from, to);
        let moves: Vec<(usize, usize)> = {
            let Some(order) = &self.order else {
                return;
            };
            let (low, high) = (order[to], order[from]);
            if low > high {
                return;
            }
            let mut ahead = self.reach(to, true, |n| order[n] <= high);
            let mut behind = self.reach(from, false, |n| order[n] >= low);
            ahead.sort_by_key(|&n| order[n]);
            behind.sort_by_key(|&n| order[n]);
            let mut places: Vec<usize> = ahead.iter().chain(&behind).map(|&n| order[n]).collect();
            places.sort_unstable();
            behind.into_iter().chain(ahead).zip(places).collect()
        };
        if let Some(order) = &mut self.order {
            for (n, place) in moves {
                order[n] = place;
            }
        }
    }
}

/// A resource link found, by unit and graph index.
pub(super) struct Found {
    pub predecessor: (usize, usize),
    pub successor: (usize, usize),
    pub resource: ResourceId,
    pub day: Date,
    pub lag: Minutes,
    pub source: ResourceLinkSource,
    /// No slack at the leveled dates (item 25), once the path is found.
    pub driving: bool,
}

impl Found {
    /// The link, by activity ID.
    pub fn link(&self, units: &[Unit<'_, '_>]) -> ResourceLink {
        let id = |(u, i): (usize, usize)| units[u].ctx.graph.activities[i].id;
        ResourceLink {
            predecessor: id(self.predecessor),
            successor: id(self.successor),
            resource: self.resource,
            day: self.day,
            lag: self.lag,
            source: self.source,
            driving: self.driving,
        }
    }
}

/// What placement has done so far, which the trials read.
pub(super) struct Placing<'p, 'u, 'a> {
    pub units: &'p [Unit<'u, 'a>],
    pub setups: &'p [Vec<Setup<'a>>],
    /// Leveled dates of the activities placed.
    pub dates: &'p [Vec<Option<Dates>>],
    pub places: &'p Places,
    /// The demand placed, without the activity whose links are found.
    pub profile: &'p Profile,
    pub users: &'p Users,
}

impl Placing<'_, '_, '_> {
    fn calendar(&self, (u, i): (usize, usize)) -> Result<&WorkCalendar, EngineError> {
        Ok(self.units[u]
            .ctx
            .level
            .as_ref()
            .ok_or(EngineError::InvalidInput("leveling calendars missing"))?
            .calendar(i))
    }

    /// The units placed activity `(u, j)` puts on `resource` by day, at its
    /// leveled dates and moved `by` working minutes.
    pub(super) fn units_on(
        &self,
        (u, j): (usize, usize),
        resource: ResourceId,
        by: i64,
    ) -> Result<BTreeMap<Date, f64>, EngineError> {
        let dates = self.dates[u][j]
            .as_ref()
            .ok_or(EngineError::InvalidInput("a candidate that isn't placed"))?;
        let calendar = self.calendar((u, j))?;
        let (start, finish) = if by == 0 {
            (dates.start, dates.finish)
        } else {
            let moved = |at: DateTime| calendar.spot(at).plus(Minutes(by));
            (moved(dates.start)?.start()?, moved(dates.finish)?.finish()?)
        };
        let span = (start, finish.max(start));
        let data_date = self.units[u].ctx.input.project.data_date;
        let units = demand(&self.setups[u][j].uses, span, calendar, data_date)
            .map_err(|_| EngineError::InvalidInput("assignment units that can't be spread"))?;
        Ok(units
            .into_iter()
            .filter(|&((_, r), _)| r == resource)
            .map(|((day, _), units)| (day, units))
            .collect())
    }
}

/// Whether `own`, an activity's units on `resource` by day, has room beside
/// the demand placed with `moved` added (item 12).
pub(super) fn room(
    own: &BTreeMap<Date, f64>,
    resource: ResourceId,
    (profile, moved): (&Profile, &BTreeMap<Date, f64>),
    pool: &mut Pool<'_>,
) -> bool {
    own.iter().all(|(&day, &units)| {
        let placed = profile.on(resource, day) + moved.get(&day).copied().unwrap_or(0.0);
        units.abs() <= NONE || within(placed, units, pool.limit(resource, day))
    })
}

/// Adds the change in a candidate's units from `before` to `after` into
/// `moved`.
pub(super) fn shift(
    moved: &mut BTreeMap<Date, f64>,
    before: &BTreeMap<Date, f64>,
    after: &BTreeMap<Date, f64>,
) {
    for (&day, &units) in before {
        *moved.entry(day).or_default() -= units;
    }
    for (&day, &units) in after {
        *moved.entry(day).or_default() += units;
    }
}

/// The resource links into activity `(v, i)`, placed at `dates` later than
/// its earliest start because a resource had no room (item 22), added to
/// `graph` as they are found.
pub(super) fn into_delayed(
    placing: &Placing<'_, '_, '_>,
    ((v, i), dates): ((usize, usize), &Dates),
    pool: &mut Pool<'_>,
    graph: &mut LinkGraph,
) -> Result<Vec<Found>, EngineError> {
    let unit = &placing.units[v];
    let setup = &placing.setups[v][i];
    let delayed = mover(unit.ctx, setup, i)?;
    let start = dates.start;
    let before = super::minute_before(delayed.calendar, start)?;
    let early = delayed.demand(before)?;
    let own = delayed.demand(start)?;
    let resources: BTreeSet<ResourceId> = setup.uses.iter().map(|u| u.resource).collect();
    let to = graph.node((v, i));
    let mut found = Vec::new();
    for resource in resources {
        // The first day of its work without room on the resource, started a
        // working minute earlier.
        let Some(day) = early.iter().find_map(|(&(day, r), &units)| {
            (r == resource && units.abs() > NONE && !placing.profile.room(r, day, units, pool))
                .then_some(day)
        }) else {
            continue;
        };
        let mut candidates = Vec::new();
        for id in placing.users.get(&(resource, day)).into_iter().flatten() {
            let Some(&place) = placing.places.get(id) else {
                continue;
            };
            let Some(theirs) = &placing.dates[place.0][place.1] else {
                continue;
            };
            if theirs.finish > start {
                continue;
            }
            let before = placing.units_on(place, resource, 0)?;
            let after = placing.units_on(place, resource, 1)?;
            candidates.push((place, theirs, before, after));
        }
        let mine: BTreeMap<Date, f64> = own
            .iter()
            .filter(|&(&(_, r), _)| r == resource)
            .map(|(&(day, _), &units)| (day, units))
            .collect();
        // A link that would close a loop is left out, and its candidate
        // takes no part. The search runs only where its answer counts.
        let loops = |place| graph.closes_loop(graph.node(place), to);
        let mut chosen = Vec::new();
        for (place, _, before, after) in &candidates {
            let mut moved = BTreeMap::new();
            shift(&mut moved, before, after);
            if !room(&mine, resource, (placing.profile, &moved), pool) && !loops(*place) {
                chosen.push(*place);
            }
        }
        if chosen.is_empty() {
            candidates.retain(|(place, ..)| !loops(*place));
        }
        if chosen.is_empty() && !candidates.is_empty() {
            let mut moved = BTreeMap::new();
            for (_, _, before, after) in &candidates {
                shift(&mut moved, before, after);
            }
            if !room(&mine, resource, (placing.profile, &moved), pool) {
                // The most units on the resource that day, then the latest
                // leveled finish, then the lowest activity ID.
                let key = |(place, theirs, before, _): &(_, &Dates, BTreeMap<Date, f64>, _)| {
                    let units = rounded(before.get(&day).copied().unwrap_or(0.0));
                    let (u, j): (usize, usize) = *place;
                    let id = placing.units[u].ctx.graph.activities[j].id;
                    (units, theirs.finish, std::cmp::Reverse(id))
                };
                if let Some(best) = candidates.iter().max_by(|a, b| {
                    let (ka, kb) = (key(a), key(b));
                    ka.0.total_cmp(&kb.0)
                        .then(ka.1.cmp(&kb.1))
                        .then(ka.2.cmp(&kb.2))
                }) {
                    chosen.push(best.0);
                }
            }
        }
        for place in chosen {
            let theirs = placing.dates[place.0][place.1]
                .as_ref()
                .ok_or(EngineError::InvalidInput("a candidate that isn't placed"))?;
            let lag = placing.calendar(place)?.work_between(theirs.finish, start);
            graph.add(graph.node(place), to);
            found.push(Found {
                predecessor: place,
                successor: (v, i),
                resource,
                day,
                lag,
                source: ResourceLinkSource::Placement,
                driving: false,
            });
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(count: usize, links: &[(usize, usize)]) -> LinkGraph {
        let mut graph = LinkGraph {
            offsets: vec![0],
            successors: vec![Vec::new(); count],
            predecessors: vec![Vec::new(); count],
            order: None,
        };
        for &(a, b) in links {
            graph.join(a, b);
        }
        graph.order = graph.sorted();
        graph
    }

    #[test]
    fn a_link_back_along_a_chain_closes_a_loop() {
        let mut g = graph(4, &[(0, 1), (1, 2)]);
        assert!(g.closes_loop(2, 0));
        assert!(g.closes_loop(1, 1));
        assert!(!g.closes_loop(0, 2));
        assert!(!g.closes_loop(3, 0));
        g.add(3, 0);
        assert!(g.closes_loop(2, 3));
    }

    #[test]
    fn links_added_against_the_first_order_keep_it_consistent() {
        // 0 and 1 are unrelated; whichever the first order puts first, links
        // added both ways round must find the loop they would close.
        let mut g = graph(4, &[(2, 3)]);
        g.add(1, 0);
        g.add(3, 1);
        assert!(g.closes_loop(0, 2));
        assert!(g.closes_loop(0, 3));
        assert!(!g.closes_loop(2, 0));
        let order = g.order.clone().unwrap();
        for (from, tos) in g.successors.iter().enumerate() {
            for &to in tos {
                assert!(order[from] < order[to], "{from} to {to}");
            }
        }
    }

    /// TF-043, item 24: put in another order, every link still runs
    /// forward, the lowest key comes first where the links allow, and the
    /// same links close a loop.
    #[test]
    fn a_new_order_keeps_links_forward_and_finds_the_same_loops() {
        let mut g = graph(6, &[(4, 1), (1, 3), (5, 0)]);
        g.add(2, 4);
        let before: Vec<bool> = (0..36).map(|n| g.closes_loop(n / 6, n % 6)).collect();
        // Keys put node 1 before node 4, which the link 4 to 1 forbids.
        let keys = [5, 0, 1, 2, 3, 4];
        g.reorder(|(_, n)| keys[n]);
        let order = g.order.clone().unwrap();
        for (from, tos) in g.successors.iter().enumerate() {
            for &to in tos {
                assert!(order[from] < order[to], "{from} to {to}");
            }
        }
        // 2 has the lowest key with nothing before it, then 4, then 1.
        assert_eq!(order[2], 0);
        assert_eq!(order[4], 1);
        assert_eq!(order[1], 2);
        let after: Vec<bool> = (0..36).map(|n| g.closes_loop(n / 6, n % 6)).collect();
        assert_eq!(before, after);
        g.add(3, 5);
        assert!(g.closes_loop(0, 2));
    }

    #[test]
    fn a_looping_graph_searches_all_of_it() {
        let mut g = graph(3, &[(0, 1), (1, 0)]);
        assert!(g.order.is_none());
        g.reorder(|(_, n)| n);
        assert!(g.order.is_none());
        assert!(g.closes_loop(1, 0));
        assert!(!g.closes_loop(0, 2));
        g.add(0, 2);
        assert!(g.closes_loop(2, 1));
    }
}
