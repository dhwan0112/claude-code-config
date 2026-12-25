use std::cmp::Reverse;
use std::collections::BTreeMap;

use crate::model::{Base, Item, ItemId, Limits, Ms, State, Status};
use crate::slots;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    Paused,
    NotApproved,
    Held,
    ActiveFull,
    OpenFull,
    HostFull(String),
    Resource(String),
    UnknownResource(String),
    OverCapacity { resource: String, units: u32, capacity: u32 },
    Budget,
    BaseUnknown(ItemId),
}

impl Why {
    pub fn text(&self) -> String {
        match self {
            Why::Paused => "paused".to_string(),
            Why::NotApproved => "waits for the person's approval".to_string(),
            Why::Held => "held".to_string(),
            Why::ActiveFull => "active slots full".to_string(),
            Why::OpenFull => "open slots full".to_string(),
            Why::HostFull(host) => format!("host {host} full"),
            Why::Resource(resource) => format!("{resource} full"),
            Why::UnknownResource(resource) => format!("no resource {resource} is configured"),
            Why::OverCapacity { resource, units, capacity } => {
                format!("needs {units} {resource} of a capacity of {capacity}")
            }
            Why::Budget => "hourly start budget spent".to_string(),
            Why::BaseUnknown(id) => format!("base @{id} has no branch yet"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    pub id: ItemId,
    pub token: u64,
    pub host: String,
    pub base: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Choice {
    pub starts: Vec<Start>,
    pub held_back: Vec<(ItemId, Why)>,
}

pub fn candidates(state: &State) -> Vec<&Item> {
    let mut ready: Vec<&Item> = state.items.iter().filter(|i| i.status == Status::Ready).collect();
    ready.sort_by_key(|i| (Reverse(i.spec.priority), i.added_ms, i.id));
    ready
}

struct Counters<'a> {
    hour: u32,
    active: u32,
    open: u32,
    hosts: BTreeMap<&'a str, u32>,
    resources: BTreeMap<&'a str, u32>,
}

impl<'a> Counters<'a> {
    fn of(state: &State, now: Ms) -> Counters<'a> {
        Counters {
            hour: state.starts_within_hour(now),
            active: state.active(None),
            open: state.open(None),
            hosts: BTreeMap::new(),
            resources: BTreeMap::new(),
        }
    }

    fn host(&mut self, state: &State, host: &'a str) -> &mut u32 {
        self.hosts.entry(host).or_insert_with(|| state.active(Some(host)))
    }

    fn resource(&mut self, state: &State, resource: &'a str) -> &mut u32 {
        self.resources.entry(resource).or_insert_with(|| state.used(resource))
    }

    fn check(&mut self, state: &State, limits: &Limits, item: &'a Item) -> Result<String, Why> {
        if !item.approved {
            return Err(Why::NotApproved);
        }
        if item.held.is_some() {
            return Err(Why::Held);
        }
        if self.hour >= limits.per_hour {
            return Err(Why::Budget);
        }
        if self.active >= limits.active {
            return Err(Why::ActiveFull);
        }
        if self.open >= limits.open {
            return Err(Why::OpenFull);
        }
        let host = item.spec.host.text();
        if let Some(cap) = limits.host_cap(host) {
            if *self.host(state, host) >= cap {
                return Err(Why::HostFull(host.to_string()));
            }
        }
        if let Some(why) = beyond_limits(limits, item) {
            return Err(why);
        }
        for (resource, units) in slots::totals(&item.spec.needs) {
            let capacity = limits.capacity(resource).unwrap_or(0);
            if self.resource(state, resource).saturating_add(units) > capacity {
                return Err(Why::Resource(resource.to_string()));
            }
        }
        match &item.spec.base {
            Base::Branch(branch) => Ok(branch.clone()),
            Base::After(dep) => state.item(*dep).and_then(|d| d.branch.clone()).ok_or(Why::BaseUnknown(*dep)),
        }
    }

    fn count(&mut self, state: &State, limits: &Limits, item: &'a Item) {
        self.hour = self.hour.saturating_add(1);
        self.active = self.active.saturating_add(1);
        self.open = self.open.saturating_add(1);
        let host = item.spec.host.text();
        if limits.host_cap(host).is_some() {
            let n = self.host(state, host);
            *n = n.saturating_add(1);
        }
        for (resource, units) in slots::totals(&item.spec.needs) {
            let n = self.resource(state, resource);
            *n = n.saturating_add(units);
        }
    }
}

fn beyond_limits(limits: &Limits, item: &Item) -> Option<Why> {
    slots::totals(&item.spec.needs).into_iter().find_map(|(resource, units)| match limits.capacity(resource) {
        None => Some(Why::UnknownResource(resource.to_string())),
        Some(capacity) if units > capacity => {
            Some(Why::OverCapacity { resource: resource.to_string(), units, capacity })
        }
        Some(_) => None,
    })
}

pub fn never_starts(state: &State, limits: &Limits, item: &Item) -> Option<Why> {
    if item.status != Status::Ready {
        return None;
    }
    beyond_limits(limits, item).or_else(|| match &item.spec.base {
        Base::After(dep) => {
            state.item(*dep).is_none_or(|d| d.status.is_final() && d.branch.is_none()).then_some(Why::BaseUnknown(*dep))
        }
        Base::Branch(_) => None,
    })
}

pub fn next(state: &State, limits: &Limits, now: Ms) -> Choice {
    let order = candidates(state);
    let mut choice = Choice::default();
    if state.brake.is_some() {
        choice.held_back = order.into_iter().map(|i| (i.id, Why::Paused)).collect();
        return choice;
    }
    let mut counters = Counters::of(state, now);
    let mut token = state.next_token;
    for item in order {
        match counters.check(state, limits, item) {
            Ok(base) => {
                counters.count(state, limits, item);
                token = token.saturating_add(1);
                choice.starts.push(Start { id: item.id, token, host: item.spec.host.text().to_string(), base });
            }
            Err(why) => choice.held_back.push((item.id, why)),
        }
    }
    choice
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Brake, Grade, Host, Lease, Need, Spec, Stop, Wait, HOUR_MS};

    const NOW: Ms = 10 * HOUR_MS;

    fn item(id: u32, spec: Spec, status: Status) -> Item {
        Item {
            id: ItemId(id),
            spec,
            by: "person".to_string(),
            by_grade: Grade::Person,
            status,
            added_ms: u64::from(id) * 10,
            since_ms: 0,
            attempts: 0,
            token: None,
            task: None,
            branch: None,
            host_used: None,
            why: String::new(),
            approved: true,
            held: None,
            version: 1,
        }
    }

    fn ready(id: u32) -> Item {
        item(id, Spec::new("work"), Status::Ready)
    }

    fn with_needs(mut it: Item, needs: &[(&str, u32)]) -> Item {
        it.spec.needs = needs.iter().map(|&(r, u)| Need { resource: r.to_string(), units: u }).collect();
        it
    }

    fn on_host(mut it: Item, host: &str) -> Item {
        it.spec.host = Host::Named(host.to_string());
        it
    }

    fn state(items: Vec<Item>) -> State {
        let next_id = items.iter().map(|i| i.id.0).max().unwrap_or(0);
        State { items, next_id, ..State::default() }
    }

    fn lease(id: u64, resource: &str, units: u32) -> Lease {
        Lease { id, resource: resource.to_string(), units, item: None, pid: 100, since_ms: 0 }
    }

    fn roomy() -> Limits {
        Limits {
            active: 100,
            open: 100,
            per_hour: 100,
            resources: vec![("heavy".to_string(), 2)],
            hosts: Vec::new(),
            start_grace_ms: 0,
            max_attempts: 3,
        }
    }

    fn started(choice: &Choice) -> Vec<u32> {
        choice.starts.iter().map(|s| s.id.0).collect()
    }

    fn held(choice: &Choice) -> Vec<(u32, Why)> {
        choice.held_back.iter().map(|(id, why)| (id.0, why.clone())).collect()
    }

    #[test]
    fn ready_items_start_by_priority_then_added_time_then_id() {
        let mut a = ready(1);
        a.spec.priority = -1;
        let mut b = ready(2);
        b.added_ms = 500;
        let mut c = ready(3);
        c.spec.priority = 5;
        let mut d = ready(4);
        d.added_ms = 500;
        let mut e = ready(5);
        e.added_ms = 100;
        let s = state(vec![a, b, c, d, e]);
        assert_eq!(started(&next(&s, &roomy(), NOW)), vec![3, 5, 2, 4, 1]);
    }

    #[test]
    fn only_ready_items_are_candidates() {
        let items: Vec<Item> = Status::ALL
            .iter()
            .enumerate()
            .map(|(n, &st)| item(u32::try_from(n).unwrap() + 1, Spec::new("w"), st))
            .collect();
        let s = state(items);
        let choice = next(&s, &roomy(), NOW);
        assert_eq!(started(&choice), vec![2]);
        assert!(choice.held_back.is_empty());
        assert_eq!(candidates(&s).iter().map(|i| i.id.0).collect::<Vec<_>>(), vec![2]);
    }

    #[test]
    fn tokens_are_next_token_plus_k_for_the_kth_start() {
        let mut s = state(vec![ready(1), with_needs(ready(2), &[("heavy", 3)]), ready(3), ready(4)]);
        s.next_token = 41;
        let choice = next(&s, &roomy(), NOW);
        let tokens: Vec<(u32, u64)> = choice.starts.iter().map(|st| (st.id.0, st.token)).collect();
        assert_eq!(tokens, vec![(1, 42), (3, 43), (4, 44)]);
    }

    #[test]
    fn a_start_carries_the_spec_host_and_the_branch_base() {
        let mut b = on_host(ready(2), "pauli");
        b.spec.base = Base::Branch("dev".to_string());
        let s = state(vec![ready(1), b]);
        let choice = next(&s, &roomy(), NOW);
        assert_eq!(
            choice.starts,
            vec![
                Start { id: ItemId(1), token: 1, host: "local".to_string(), base: "main".to_string() },
                Start { id: ItemId(2), token: 2, host: "pauli".to_string(), base: "dev".to_string() },
            ]
        );
    }

    #[test]
    fn a_later_smaller_item_backfills_past_one_that_does_not_fit() {
        let mut big = with_needs(ready(1), &[("heavy", 2)]);
        big.spec.priority = 9;
        let small = with_needs(ready(2), &[("heavy", 1)]);
        let mut s = state(vec![big, small, ready(3)]);
        s.leases.push(lease(1, "heavy", 1));
        let choice = next(&s, &roomy(), NOW);
        assert_eq!(started(&choice), vec![2, 3]);
        assert_eq!(held(&choice), vec![(1, Why::Resource("heavy".to_string()))]);
    }

    #[test]
    fn the_first_failing_reason_follows_the_fixed_order() {
        let mut dep = on_host(with_needs(item(1, Spec::new("dep"), Status::Running), &[("heavy", 2)]), "box");
        dep.token = Some(1);
        let mut cand = on_host(with_needs(ready(2), &[("heavy", 1)]), "box");
        cand.spec.base = Base::After(ItemId(1));
        cand.spec.after = vec![ItemId(1)];
        let mut s = state(vec![dep, cand]);
        s.starts_ms = vec![NOW - 5];
        let mut limits = Limits {
            active: 1,
            open: 1,
            per_hour: 1,
            resources: vec![("heavy".to_string(), 2)],
            hosts: vec![("box".to_string(), 1)],
            start_grace_ms: 0,
            max_attempts: 3,
        };
        let reason = |s: &State, l: &Limits| held(&next(s, l, NOW)).first().map(|(_, w)| w.clone());
        assert_eq!(reason(&s, &limits), Some(Why::Budget));
        limits.per_hour = 5;
        assert_eq!(reason(&s, &limits), Some(Why::ActiveFull));
        limits.active = 5;
        assert_eq!(reason(&s, &limits), Some(Why::OpenFull));
        limits.open = 5;
        assert_eq!(reason(&s, &limits), Some(Why::HostFull("box".to_string())));
        limits.hosts = vec![("box".to_string(), 5)];
        assert_eq!(reason(&s, &limits), Some(Why::Resource("heavy".to_string())));
        limits.resources = vec![("heavy".to_string(), 5)];
        assert_eq!(reason(&s, &limits), Some(Why::BaseUnknown(ItemId(1))));
        s.items[0].branch = Some("haetty/t1".to_string());
        let choice = next(&s, &limits, NOW);
        assert!(choice.held_back.is_empty());
        assert_eq!(choice.starts[0].base, "haetty/t1");
    }

    #[test]
    fn per_host_caps_count_host_used_and_earlier_starts_of_the_same_choice() {
        let limits = Limits { hosts: vec![("pauli".to_string(), 2)], ..roomy() };
        let s =
            state(vec![on_host(ready(1), "pauli"), on_host(ready(2), "pauli"), ready(3), on_host(ready(4), "pauli")]);
        let choice = next(&s, &limits, NOW);
        assert_eq!(started(&choice), vec![1, 2, 3]);
        assert_eq!(held(&choice), vec![(4, Why::HostFull("pauli".to_string()))]);

        let mut elsewhere = item(5, Spec::new("moved"), Status::Running);
        elsewhere.host_used = Some("pauli".to_string());
        let mut idle = on_host(item(6, Spec::new("idle"), Status::Waiting(Wait::Asks)), "pauli");
        idle.host_used = Some("pauli".to_string());
        let mut s = state(vec![on_host(ready(1), "pauli"), on_host(ready(2), "pauli"), ready(3), elsewhere, idle]);
        s.next_id = 6;
        let choice = next(&s, &limits, NOW);
        assert_eq!(started(&choice), vec![1, 3]);
        assert_eq!(held(&choice), vec![(2, Why::HostFull("pauli".to_string()))]);
    }

    #[test]
    fn a_host_without_a_cap_is_limited_only_by_the_global_counts() {
        let limits = Limits { active: 2, hosts: vec![("pauli".to_string(), 1)], ..roomy() };
        let s = state(vec![on_host(ready(1), "dirac"), on_host(ready(2), "dirac"), on_host(ready(3), "dirac")]);
        let choice = next(&s, &limits, NOW);
        assert_eq!(started(&choice), vec![1, 2]);
        assert_eq!(held(&choice), vec![(3, Why::ActiveFull)]);
    }

    #[test]
    fn resources_count_held_item_needs_and_leases() {
        let holding = with_needs(item(1, Spec::new("bg"), Status::Background), &[("heavy", 1)]);
        let not_holding = with_needs(item(2, Spec::new("held"), Status::Waiting(Wait::Held)), &[("heavy", 1)]);
        let stopped = with_needs(item(3, Spec::new("lost"), Status::Stopped(Stop::Lost)), &[("heavy", 1)]);
        let cand = with_needs(ready(4), &[("heavy", 1)]);
        let mut s = state(vec![holding, not_holding, stopped, cand]);
        s.leases.push(lease(1, "heavy", 1));
        assert_eq!(held(&next(&s, &roomy(), NOW)), vec![(4, Why::Resource("heavy".to_string()))]);
        s.leases.clear();
        assert_eq!(started(&next(&s, &roomy(), NOW)), vec![4]);
        s.items[1].status = Status::Waiting(Wait::Asks);
        assert_eq!(held(&next(&s, &roomy(), NOW)), vec![(4, Why::Resource("heavy".to_string()))]);
    }

    #[test]
    fn resources_count_earlier_starts_of_the_same_choice() {
        let s = state(vec![
            with_needs(ready(1), &[("heavy", 1)]),
            with_needs(ready(2), &[("heavy", 1)]),
            with_needs(ready(3), &[("heavy", 1)]),
        ]);
        let choice = next(&s, &roomy(), NOW);
        assert_eq!(started(&choice), vec![1, 2]);
        assert_eq!(held(&choice), vec![(3, Why::Resource("heavy".to_string()))]);
    }

    #[test]
    fn an_unknown_resource_holds_the_item_back_naming_it() {
        let s = state(vec![with_needs(ready(1), &[("heavy", 1), ("gpu", 1)]), ready(2)]);
        let choice = next(&s, &roomy(), NOW);
        assert_eq!(started(&choice), vec![2]);
        assert_eq!(held(&choice), vec![(1, Why::UnknownResource("gpu".to_string()))]);
        assert_eq!(never_starts(&s, &roomy(), &s.items[0]), Some(Why::UnknownResource("gpu".to_string())));
        assert_eq!(never_starts(&s, &roomy(), &s.items[1]), None);
    }

    #[test]
    fn a_need_larger_than_the_capacity_is_held_back_as_never_fitting() {
        let s = state(vec![with_needs(ready(1), &[("heavy", 2), ("heavy", 1)]), with_needs(ready(2), &[("heavy", 2)])]);
        let limits = Limits { resources: vec![("heavy".to_string(), 2)], ..roomy() };
        let choice = next(&s, &limits, NOW);
        let over = Why::OverCapacity { resource: "heavy".to_string(), units: 3, capacity: 2 };
        assert_eq!(started(&choice), vec![2]);
        assert_eq!(held(&choice), vec![(1, over.clone())]);
        assert_eq!(never_starts(&s, &limits, &s.items[0]), Some(over));
        assert_eq!(never_starts(&s, &limits, &s.items[1]), None);
    }

    #[test]
    fn a_base_whose_item_ended_without_a_branch_never_starts() {
        let mut base = item(1, Spec::new("base"), Status::Done);
        base.branch = None;
        let mut dep = ready(2);
        dep.spec.after = vec![ItemId(1)];
        dep.spec.base = Base::After(ItemId(1));
        let s = state(vec![base, dep]);
        assert_eq!(held(&next(&s, &roomy(), NOW)), vec![(2, Why::BaseUnknown(ItemId(1)))]);
        assert_eq!(never_starts(&s, &roomy(), &s.items[1]), Some(Why::BaseUnknown(ItemId(1))));
        let mut branched = s.clone();
        branched.items[0].branch = Some("task/t1".to_string());
        assert_eq!(never_starts(&branched, &roomy(), &branched.items[1]), None);
        assert_eq!(started(&next(&branched, &roomy(), NOW)), vec![2]);
    }

    #[test]
    fn the_hourly_budget_is_a_sliding_window() {
        let limits = Limits { per_hour: 2, ..roomy() };
        let mut s = state(vec![ready(1), ready(2), ready(3)]);
        s.starts_ms = vec![NOW - HOUR_MS, NOW - HOUR_MS + 1];
        let choice = next(&s, &limits, NOW);
        assert_eq!(started(&choice), vec![1]);
        assert_eq!(held(&choice), vec![(2, Why::Budget), (3, Why::Budget)]);
        assert_eq!(started(&next(&s, &limits, NOW + 1)), vec![1, 2]);
        assert_eq!(started(&next(&s, &limits, NOW - 1)), Vec::<u32>::new());
    }

    #[test]
    fn a_brake_holds_every_candidate_back_as_paused_in_start_order() {
        let mut b = ready(2);
        b.spec.priority = 3;
        let mut s = state(vec![ready(1), b, ready(3)]);
        s.brake = Some(Brake { grade: Grade::Plan, by: "plan".to_string(), reason: "r".to_string(), at_ms: 1 });
        let choice = next(&s, &roomy(), NOW);
        assert!(choice.starts.is_empty());
        assert_eq!(held(&choice), vec![(2, Why::Paused), (1, Why::Paused), (3, Why::Paused)]);
    }

    #[test]
    fn an_after_base_resolves_to_the_dependency_branch_or_waits_for_it() {
        let mut dep = item(1, Spec::new("dep"), Status::Done);
        dep.branch = Some("haetty/t7".to_string());
        let mut known = ready(2);
        known.spec.base = Base::After(ItemId(1));
        let mut no_branch = ready(3);
        no_branch.spec.base = Base::After(ItemId(4));
        let unbranched = item(4, Spec::new("dep2"), Status::Done);
        let mut missing = ready(5);
        missing.spec.base = Base::After(ItemId(9));
        let s = state(vec![dep, known, no_branch, unbranched, missing]);
        let choice = next(&s, &roomy(), NOW);
        assert_eq!(
            choice.starts.iter().map(|st| (st.id.0, st.base.as_str())).collect::<Vec<_>>(),
            vec![(2, "haetty/t7")]
        );
        assert_eq!(held(&choice), vec![(3, Why::BaseUnknown(ItemId(4))), (5, Why::BaseUnknown(ItemId(9)))]);
    }

    #[test]
    fn counts_already_above_a_limit_hold_back_without_failing() {
        let mut items: Vec<Item> = (1..=4).map(|n| item(n, Spec::new("r"), Status::Running)).collect();
        items.push(ready(5));
        let s = state(items);
        let limits = Limits { active: 3, ..roomy() };
        assert_eq!(held(&next(&s, &limits, NOW)), vec![(5, Why::ActiveFull)]);
    }

    #[test]
    fn every_reason_has_a_short_text() {
        assert_eq!(Why::Paused.text(), "paused");
        assert_eq!(Why::ActiveFull.text(), "active slots full");
        assert_eq!(Why::OpenFull.text(), "open slots full");
        assert_eq!(Why::HostFull("pauli".to_string()).text(), "host pauli full");
        assert_eq!(Why::Resource("heavy".to_string()).text(), "heavy full");
        assert_eq!(Why::UnknownResource("gpu".to_string()).text(), "no resource gpu is configured");
        let over = Why::OverCapacity { resource: "heavy".to_string(), units: 3, capacity: 2 };
        assert_eq!(over.text(), "needs 3 heavy of a capacity of 2");
        assert_eq!(Why::Budget.text(), "hourly start budget spent");
        assert_eq!(Why::BaseUnknown(ItemId(3)).text(), "base @q3 has no branch yet");
    }

    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 33
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }

        fn small(&mut self, n: u32) -> u32 {
            u32::try_from(self.below(u64::from(n))).unwrap()
        }

        fn chance(&mut self, one_in: u64) -> bool {
            self.below(one_in) == 0
        }
    }

    const HOSTS: [&str; 3] = ["local", "pauli", "dirac"];
    const RESOURCES: [&str; 3] = ["heavy", "gpu", "disk"];

    fn generated_limits(rng: &mut Lcg) -> Limits {
        let mut hosts = Vec::new();
        if rng.chance(2) {
            hosts.push(("pauli".to_string(), rng.small(3)));
        }
        if rng.chance(3) {
            hosts.push(("local".to_string(), rng.small(4)));
        }
        Limits {
            active: rng.small(9),
            open: rng.small(13),
            per_hour: rng.small(10),
            resources: vec![("heavy".to_string(), rng.small(4)), ("gpu".to_string(), rng.small(3))],
            hosts,
            start_grace_ms: 0,
            max_attempts: 3,
        }
    }

    fn generated_state(rng: &mut Lcg) -> State {
        let n = rng.small(12) + 1;
        let mut items = Vec::new();
        for id in 1..=n {
            let status = Status::ALL[usize::try_from(rng.below(15)).unwrap()];
            let status = if rng.chance(3) { Status::Ready } else { status };
            let mut it = item(id, Spec::new("gen"), status);
            it.added_ms = rng.below(5);
            it.spec.priority = i32::try_from(rng.below(3)).unwrap();
            let host = HOSTS[usize::try_from(rng.below(3)).unwrap()];
            it.spec.host = Host::parse(host).unwrap();
            if !matches!(status, Status::Pending | Status::Ready) && rng.chance(3) {
                it.host_used = Some(HOSTS[usize::try_from(rng.below(3)).unwrap()].to_string());
            }
            for _ in 0..rng.below(4).saturating_sub(1) {
                let resource = RESOURCES[[0, 0, 0, 1, 1, 2][usize::try_from(rng.below(6)).unwrap()]];
                it.spec.needs.push(Need { resource: resource.to_string(), units: rng.small(3) + 1 });
            }
            if id > 1 && rng.chance(3) {
                it.spec.base = Base::After(ItemId(rng.small(id - 1) + 1));
            }
            if rng.chance(2) {
                it.branch = Some(format!("haetty/t{id}"));
            }
            items.push(it);
        }
        let mut s = state(items);
        for lease_id in 1..=rng.below(4) {
            let resource = RESOURCES[usize::try_from(rng.below(2)).unwrap()];
            s.leases.push(lease(lease_id, resource, rng.small(2) + 1));
        }
        s.next_lease = s.leases.len() as u64;
        for _ in 0..rng.below(4) {
            s.starts_ms.push(NOW - rng.below(2 * HOUR_MS));
        }
        s.next_token = rng.below(50);
        if rng.chance(8) {
            s.brake = Some(Brake { grade: Grade::Person, by: "person".to_string(), reason: String::new(), at_ms: 0 });
        }
        s
    }

    fn shuffled(s: &State, rng: &mut Lcg) -> State {
        let mut out = s.clone();
        for i in (1..out.items.len()).rev() {
            let j = usize::try_from(rng.below(u64::try_from(i).unwrap() + 1)).unwrap();
            out.items.swap(i, j);
        }
        out
    }

    fn apply_starts(s: &State, starts: &[Start], now: Ms) -> State {
        let mut out = s.clone();
        for st in starts {
            let it = out.item_mut(st.id).unwrap();
            it.status = Status::Starting;
            it.token = Some(st.token);
            it.host_used = Some(st.host.clone());
            it.attempts += 1;
            out.starts_ms.push(now);
            out.next_token = st.token;
        }
        out
    }

    fn could_start_alone(s: &State, limits: &Limits, now: Ms, it: &Item) -> bool {
        let host = it.spec.host.text();
        s.starts_within_hour(now) < limits.per_hour
            && s.active(None) < limits.active
            && s.open(None) < limits.open
            && limits.host_cap(host).is_none_or(|cap| s.active(Some(host)) < cap)
            && slots::fits(s, limits, &it.spec.needs).is_ok()
            && match &it.spec.base {
                Base::Branch(_) => true,
                Base::After(dep) => s.item(*dep).is_some_and(|d| d.branch.is_some()),
            }
    }

    #[test]
    fn the_choice_does_not_depend_on_the_order_of_items() {
        let mut rng = Lcg(7);
        for _ in 0..300 {
            let limits = generated_limits(&mut rng);
            let s = generated_state(&mut rng);
            let expected = next(&s, &limits, NOW);
            for _ in 0..5 {
                assert_eq!(next(&shuffled(&s, &mut rng), &limits, NOW), expected);
            }
        }
    }

    #[test]
    fn no_ready_item_that_could_start_alone_is_left_behind() {
        let mut rng = Lcg(2026);
        let mut starts_seen = 0;
        let mut held_seen = 0;
        let mut backfills = 0;
        for _ in 0..2000 {
            let limits = generated_limits(&mut rng);
            let before = generated_state(&mut rng);
            let choice = next(&before, &limits, NOW);
            let ready_ids: Vec<ItemId> = candidates(&before).iter().map(|i| i.id).collect();
            let mut decided: Vec<ItemId> =
                choice.starts.iter().map(|st| st.id).chain(choice.held_back.iter().map(|(id, _)| *id)).collect();
            decided.sort();
            let mut expected_ids = ready_ids.clone();
            expected_ids.sort();
            assert_eq!(decided, expected_ids);
            if before.brake.is_some() {
                assert!(choice.starts.is_empty());
                continue;
            }
            let after = apply_starts(&before, &choice.starts, NOW);
            for (id, why) in &choice.held_back {
                let it = after.item(*id).unwrap();
                assert!(!could_start_alone(&after, &limits, NOW, it), "{id} held back as {why:?} could start");
            }
            if !choice.starts.is_empty() {
                assert!(after.active(None) <= limits.active.max(before.active(None)));
                assert!(after.open(None) <= limits.open.max(before.open(None)));
                assert!(after.starts_within_hour(NOW) <= limits.per_hour.max(before.starts_within_hour(NOW)));
                for (resource, capacity) in &limits.resources {
                    assert!(after.used(resource) <= (*capacity).max(before.used(resource)));
                }
                for (host, cap) in &limits.hosts {
                    assert!(after.active(Some(host)) <= (*cap).max(before.active(Some(host))));
                }
            }
            let first_held = choice.held_back.first().and_then(|(id, _)| ready_ids.iter().position(|r| r == id));
            let last_start = choice.starts.last().and_then(|st| ready_ids.iter().position(|r| *r == st.id));
            if let (Some(h), Some(s)) = (first_held, last_start) {
                if s > h {
                    backfills += 1;
                }
            }
            starts_seen += choice.starts.len();
            held_seen += choice.held_back.len();
        }
        assert!(starts_seen > 500, "{starts_seen} starts");
        assert!(held_seen > 1000, "{held_seen} held");
        assert!(backfills > 100, "{backfills} backfills");
    }

    #[test]
    fn an_unapproved_or_held_item_is_held_back_and_the_next_one_starts_in_its_place() {
        let mut first = ready(1);
        first.approved = false;
        let mut second = ready(2);
        second.held = Some(Grade::Plan);
        let limits = Limits { active: 1, ..roomy() };
        let choice = next(&state(vec![first, second, ready(3), ready(4)]), &limits, NOW);
        assert_eq!(started(&choice), vec![3]);
        assert_eq!(held(&choice), vec![(1, Why::NotApproved), (2, Why::Held), (4, Why::ActiveFull)]);
        assert_eq!(Why::NotApproved.text(), "waits for the person's approval");
        assert_eq!(Why::Held.text(), "held");
    }

    #[test]
    fn approval_is_looked_at_before_the_hold_and_every_limit() {
        let mut both = ready(1);
        both.approved = false;
        both.held = Some(Grade::Person);
        let limits = Limits { active: 0, per_hour: 0, ..roomy() };
        let choice = next(&state(vec![both]), &limits, NOW);
        assert_eq!(held(&choice), vec![(1, Why::NotApproved)]);
        let mut held_only = ready(1);
        held_only.held = Some(Grade::Person);
        assert_eq!(held(&next(&state(vec![held_only]), &limits, NOW)), vec![(1, Why::Held)]);
    }

    #[test]
    fn under_a_brake_unapproved_and_held_items_are_held_back_as_paused_like_the_rest() {
        let mut first = ready(1);
        first.approved = false;
        let mut second = ready(2);
        second.held = Some(Grade::Plan);
        let mut s = state(vec![first, second]);
        s.brake = Some(Brake { grade: Grade::Person, by: "person".to_string(), reason: "stop".to_string(), at_ms: 1 });
        assert_eq!(held(&next(&s, &roomy(), NOW)), vec![(1, Why::Paused), (2, Why::Paused)]);
    }
}
