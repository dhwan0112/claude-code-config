use crate::model::{ItemId, Lease, Limits, Ms, Need, Op, State};
use crate::queue;

pub(crate) fn totals(needs: &[Need]) -> Vec<(&str, u32)> {
    let mut out: Vec<(&str, u32)> = Vec::new();
    for need in needs {
        match out.iter_mut().find(|(resource, _)| *resource == need.resource) {
            Some((_, units)) => *units = units.saturating_add(need.units),
            None => out.push((need.resource.as_str(), need.units)),
        }
    }
    out
}

pub fn fits(state: &State, limits: &Limits, needs: &[Need]) -> Result<(), String> {
    for (resource, units) in totals(needs) {
        let capacity = limits.capacity(resource).ok_or_else(|| format!("unknown resource {resource}"))?;
        let used = state.used(resource);
        if used.saturating_add(units) > capacity {
            return Err(busy_text(state, resource, used, capacity, units));
        }
    }
    Ok(())
}

fn busy_text(state: &State, resource: &str, used: u32, capacity: u32, units: u32) -> String {
    let held_by = holders(state, resource);
    let mut text = format!("{resource}: {used} of {capacity} in use");
    if !held_by.is_empty() {
        text = format!("{text} ({})", held_by.join(", "));
    }
    if used < capacity {
        text = format!("{text}, {units} wanted");
    }
    text
}

pub fn take(
    state: &State,
    limits: &Limits,
    resource: &str,
    units: u32,
    item: Option<ItemId>,
    pid: u32,
    now: Ms,
) -> Result<Op, String> {
    let lease = state.next_lease.checked_add(1).ok_or_else(|| "no lease id is left".to_string())?;
    let op = Op::Take { lease, resource: resource.to_string(), units, item, pid, at_ms: now };
    queue::validate(state, &op)?;
    fits(state, limits, &[Need { resource: resource.to_string(), units }])?;
    Ok(op)
}

pub fn give(state: &State, lease: u64, now: Ms) -> Result<Op, String> {
    let op = Op::Give { lease, at_ms: now };
    queue::validate(state, &op)?;
    Ok(op)
}

pub fn reclaim(state: &State, alive: &dyn Fn(u32) -> bool, now: Ms) -> Vec<Op> {
    let mut dead: Vec<&Lease> = state.leases.iter().filter(|l| !alive(l.pid)).collect();
    dead.sort_by_key(|l| l.id);
    dead.into_iter().map(|l| Op::Give { lease: l.id, at_ms: now }).collect()
}

pub fn holders(state: &State, resource: &str) -> Vec<String> {
    let mut items: Vec<ItemId> = state
        .items
        .iter()
        .filter(|i| i.status.holds_needs() && i.spec.needs.iter().any(|n| n.resource == resource))
        .map(|i| i.id)
        .collect();
    items.sort();
    items.dedup();
    let mut leases: Vec<&Lease> = state.leases.iter().filter(|l| l.resource == resource).collect();
    leases.sort_by_key(|l| l.id);
    items.into_iter().map(|id| id.to_string()).chain(leases.into_iter().map(lease_holder)).collect()
}

fn lease_holder(lease: &Lease) -> String {
    match lease.item {
        Some(id) => format!("pid {} ({id})", lease.pid),
        None => format!("pid {}", lease.pid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Grade, Item, Spec, Status, Wait};

    fn item(id: u32, spec: Spec, status: Status) -> Item {
        Item {
            id: ItemId(id),
            spec,
            by: "person".to_string(),
            by_grade: Grade::Person,
            status,
            added_ms: u64::from(id),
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

    fn needing(id: u32, needs: &[(&str, u32)], status: Status) -> Item {
        let mut spec = Spec::new("work");
        spec.needs = needs.iter().map(|&(r, u)| Need { resource: r.to_string(), units: u }).collect();
        item(id, spec, status)
    }

    fn lease(id: u64, resource: &str, units: u32, item: Option<u32>, pid: u32) -> Lease {
        Lease { id, resource: resource.to_string(), units, item: item.map(ItemId), pid, since_ms: 0 }
    }

    fn need(resource: &str, units: u32) -> Need {
        Need { resource: resource.to_string(), units }
    }

    fn limits() -> Limits {
        Limits { resources: vec![("heavy".to_string(), 2), ("gpu".to_string(), 1)], ..Limits::default() }
    }

    #[test]
    fn fits_accepts_needs_within_capacity_and_no_needs_at_all() {
        let state = State::default();
        assert_eq!(fits(&state, &limits(), &[]), Ok(()));
        assert_eq!(fits(&state, &limits(), &[need("heavy", 2), need("gpu", 1)]), Ok(()));
    }

    #[test]
    fn fits_names_an_unknown_resource() {
        let state = State::default();
        assert_eq!(fits(&state, &limits(), &[need("heavy", 1), need("disk", 1)]), Err("unknown resource disk".into()));
    }

    #[test]
    fn fits_counts_item_needs_only_while_they_are_held_and_adds_leases() {
        let mut state = State {
            items: vec![
                needing(1, &[("heavy", 1)], Status::Background),
                needing(2, &[("heavy", 1)], Status::Waiting(Wait::Held)),
                needing(3, &[("heavy", 1)], Status::Ready),
            ],
            leases: vec![lease(1, "heavy", 1, None, 10)],
            ..State::default()
        };
        assert!(fits(&state, &limits(), &[need("heavy", 1)]).is_err());
        state.leases.clear();
        assert_eq!(fits(&state, &limits(), &[need("heavy", 1)]), Ok(()));
        state.items[1].status = Status::Waiting(Wait::Asks);
        assert!(fits(&state, &limits(), &[need("heavy", 1)]).is_err());
    }

    #[test]
    fn fits_sums_repeated_needs_of_one_resource() {
        let state = State::default();
        assert!(fits(&state, &limits(), &[need("heavy", 1), need("heavy", 2)]).is_err());
        assert_eq!(fits(&state, &limits(), &[need("heavy", 1), need("heavy", 1)]), Ok(()));
    }

    #[test]
    fn take_returns_the_next_lease_when_it_fits() {
        let state = State { next_lease: 6, items: vec![needing(4, &[], Status::Running)], ..State::default() };
        assert_eq!(
            take(&state, &limits(), "heavy", 2, Some(ItemId(4)), 4242, 900),
            Ok(Op::Take {
                lease: 7,
                resource: "heavy".to_string(),
                units: 2,
                item: Some(ItemId(4)),
                pid: 4242,
                at_ms: 900
            })
        );
    }

    #[test]
    fn take_refuses_a_full_resource_listing_its_holders() {
        let state = State {
            items: vec![needing(3, &[("heavy", 1)], Status::Running)],
            leases: vec![lease(1, "heavy", 1, None, 4242)],
            ..State::default()
        };
        assert_eq!(take(&state, &limits(), "heavy", 1, None, 7, 0), Err("heavy: 2 of 2 in use (q3, pid 4242)".into()));
    }

    #[test]
    fn take_refuses_more_units_than_are_free_saying_how_many_were_wanted() {
        let state = State { items: vec![needing(3, &[("heavy", 1)], Status::Starting)], ..State::default() };
        assert_eq!(take(&state, &limits(), "heavy", 2, None, 7, 0), Err("heavy: 1 of 2 in use (q3), 2 wanted".into()));
        assert_eq!(
            take(&State::default(), &limits(), "heavy", 3, None, 7, 0),
            Err("heavy: 0 of 2 in use, 3 wanted".into())
        );
    }

    #[test]
    fn take_refuses_zero_units_and_an_unknown_resource() {
        let state = State::default();
        assert_eq!(take(&state, &limits(), "heavy", 0, None, 7, 0), Err("heavy: a lease of 0 units".into()));
        assert_eq!(take(&state, &limits(), "disk", 1, None, 7, 0), Err("unknown resource disk".into()));
    }

    #[test]
    fn take_and_give_refuse_what_the_queue_would_refuse_with_the_same_words() {
        let state = State::default();
        let unknown_item = take(&state, &limits(), "heavy", 1, Some(ItemId(9)), 7, 0);
        assert_eq!(unknown_item, Err("q9: no such item".into()));
        assert!(take(&state, &limits(), "heavy load", 1, None, 7, 0).unwrap_err().contains("resource name"));
        let full = State { next_lease: u64::MAX, ..State::default() };
        assert_eq!(take(&full, &limits(), "heavy", 1, None, 7, 0), Err("no lease id is left".into()));
        let op = take(&state, &limits(), "heavy", 1, None, 7, 0).unwrap();
        let mut applied = state.clone();
        crate::queue::apply(&mut applied, &op).unwrap();
        assert_eq!(give(&applied, 1, 5), Ok(Op::Give { lease: 1, at_ms: 5 }));
    }

    #[test]
    fn give_returns_a_known_lease_and_refuses_an_unknown_one() {
        let state = State { leases: vec![lease(3, "heavy", 1, None, 10)], ..State::default() };
        assert_eq!(give(&state, 3, 50), Ok(Op::Give { lease: 3, at_ms: 50 }));
        assert_eq!(give(&state, 4, 50), Err("lease 4: no such lease".into()));
    }

    #[test]
    fn reclaim_gives_back_the_leases_of_dead_pids_in_lease_order() {
        let state = State {
            leases: vec![
                lease(9, "heavy", 1, None, 300),
                lease(2, "gpu", 1, Some(1), 200),
                lease(5, "heavy", 1, None, 100),
                lease(4, "heavy", 1, None, 300),
            ],
            ..State::default()
        };
        let alive = |pid: u32| pid == 100;
        assert_eq!(
            reclaim(&state, &alive, 77),
            vec![Op::Give { lease: 2, at_ms: 77 }, Op::Give { lease: 4, at_ms: 77 }, Op::Give { lease: 9, at_ms: 77 }]
        );
        assert_eq!(reclaim(&state, &|_| true, 77), Vec::new());
    }

    #[test]
    fn holders_lists_items_by_id_then_leases_by_lease_id() {
        let state = State {
            items: vec![
                needing(7, &[("heavy", 1)], Status::Running),
                needing(5, &[("heavy", 1)], Status::Waiting(Wait::Held)),
                needing(3, &[("heavy", 1), ("heavy", 1)], Status::Waiting(Wait::Asks)),
                needing(2, &[("gpu", 1)], Status::Running),
            ],
            leases: vec![
                lease(4, "heavy", 1, Some(5), 4242),
                lease(2, "heavy", 1, None, 77),
                lease(1, "gpu", 1, None, 9),
            ],
            ..State::default()
        };
        assert_eq!(holders(&state, "heavy"), vec!["q3", "q7", "pid 77", "pid 4242 (q5)"]);
        assert_eq!(holders(&state, "gpu"), vec!["q2", "pid 9"]);
        assert_eq!(holders(&state, "disk"), Vec::<String>::new());
    }
}
