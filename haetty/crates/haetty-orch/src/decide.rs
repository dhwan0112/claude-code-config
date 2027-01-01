use crate::model::{Brake, Grade, Item, ItemId, Limits, Ms, State, Status, Stop, Wait};
use crate::pick::{self, Why};

pub const STUCK_DEP: &str = "stuck_dep";
pub const PAUSED: &str = "paused";
pub const OUTSIDE: &str = "mcp-";
pub const OPEN_FULL: &str = "open_full";
pub const CANNOT_START: &str = "cannot_start";
pub const APPROVE: &str = "approve";

pub const STUCK_DEP_ACTION: &str = "edit its after list or cancel";
pub const PAUSED_ACTION: &str = "resume";
pub const OPEN_FULL_ACTION: &str = "act on a waiting item to free a slot";
pub const CANNOT_START_ACTION: &str = "edit its needs or base, or cancel";
pub const APPROVE_ACTION: &str = "approve it: haetty orch show qN, then haetty orch approve qN --seen VERSION";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub item: Option<ItemId>,
    pub what: &'static str,
    pub since_ms: Ms,
    pub action: &'static str,
    pub detail: String,
}

pub fn action_for(status: Status) -> Option<&'static str> {
    match status {
        Status::Waiting(Wait::Asks) => Some("answer it in its tab"),
        Status::Waiting(Wait::Held) => Some("start it (click or Enter)"),
        Status::Waiting(Wait::NoTurnYet) => Some("open its tab: a start-up question?"),
        Status::Waiting(Wait::Blocked) => Some("read BLOCKERS; send, accept or cancel"),
        Status::Waiting(Wait::NeedsReview) => Some("review; accept or send"),
        Status::Waiting(Wait::NoReport) => Some("read its last turn; send, accept or cancel"),
        Status::Stopped(Stop::StartRefused) => Some("fix the cause, then requeue or cancel"),
        Status::Stopped(Stop::Lost) => Some("restore its tab, or requeue or cancel"),
        Status::Stopped(Stop::GaveUp) => Some("cancel, skip, or raise orch-max-attempts and requeue"),
        Status::Pending
        | Status::Ready
        | Status::Starting
        | Status::Running
        | Status::Background
        | Status::Done
        | Status::Cancelled
        | Status::Skipped => None,
    }
}

pub fn list(state: &State, limits: &Limits, _now: Ms) -> Vec<Decision> {
    let mut out: Vec<Decision> = state.items.iter().filter_map(|i| of_item(state, limits, i)).collect();
    out.extend(state.items.iter().filter_map(unapproved));
    out.extend(paused(state));
    out.extend(open_full(state, limits));
    out.sort_by_key(|d| (d.item.is_none(), d.since_ms, d.item, d.what));
    out
}

fn of_item(state: &State, limits: &Limits, item: &Item) -> Option<Decision> {
    match item.status {
        Status::Pending => return stuck(state, item),
        Status::Ready => return cannot_start(state, limits, item),
        _ => {}
    }
    let action = action_for(item.status)?;
    let detail = match item.status {
        Status::Stopped(Stop::StartRefused | Stop::GaveUp) => item.why.clone(),
        _ => item.spec.title.clone(),
    };
    Some(Decision { item: Some(item.id), what: item.status.word(), since_ms: item.since_ms, action, detail })
}

fn unapproved(item: &Item) -> Option<Decision> {
    (!item.approved && !item.status.is_final()).then(|| Decision {
        item: Some(item.id),
        what: APPROVE,
        since_ms: item.added_ms,
        action: APPROVE_ACTION,
        detail: item.spec.title.clone(),
    })
}

fn cannot_start(state: &State, limits: &Limits, item: &Item) -> Option<Decision> {
    let detail = match pick::never_starts(state, limits, item)? {
        Why::BaseUnknown(dep) => format!("base @{dep}: {dep} ended without a branch"),
        why => why.text(),
    };
    Some(Decision {
        item: Some(item.id),
        what: CANNOT_START,
        since_ms: item.since_ms,
        action: CANNOT_START_ACTION,
        detail,
    })
}

fn stuck_dep_status(status: Status) -> bool {
    matches!(status, Status::Cancelled | Status::Stopped(_))
}

fn stuck(state: &State, item: &Item) -> Option<Decision> {
    let deps: Vec<&Item> =
        item.spec.after.iter().filter_map(|d| state.item(*d)).filter(|d| stuck_dep_status(d.status)).collect();
    let first = deps.iter().map(|d| d.since_ms).min()?;
    let named: Vec<String> = deps.iter().map(|d| format!("{} ({})", d.id, d.status.word())).collect();
    Some(Decision {
        item: Some(item.id),
        what: STUCK_DEP,
        since_ms: item.since_ms.max(first),
        action: STUCK_DEP_ACTION,
        detail: format!("after {}", named.join(", ")),
    })
}

fn paused(state: &State) -> Option<Decision> {
    let listed = |b: &&Brake| b.grade == Grade::Person || b.is_stop() || b.by.starts_with(OUTSIDE);
    let brake = state.brake.as_ref().filter(listed)?;
    let detail = if brake.reason.is_empty() { brake.by.clone() } else { format!("{}: {}", brake.by, brake.reason) };
    Some(Decision { item: None, what: PAUSED, since_ms: brake.at_ms, action: PAUSED_ACTION, detail })
}

fn open_full(state: &State, limits: &Limits) -> Option<Decision> {
    let ready_since = state.items.iter().filter(|i| i.status == Status::Ready).map(|i| i.since_ms).min()?;
    let ready = state.items.iter().filter(|i| i.status == Status::Ready).count();
    let open: Vec<&Item> = state.items.iter().filter(|i| i.status.holds_open()).collect();
    let open_since = open.iter().map(|i| i.since_ms).max()?;
    let count = u32::try_from(open.len()).unwrap_or(u32::MAX);
    if count < limits.open || !open.iter().all(|i| matches!(i.status, Status::Waiting(_))) {
        return None;
    }
    Some(Decision {
        item: None,
        what: OPEN_FULL,
        since_ms: open_since.max(ready_since),
        action: OPEN_FULL_ACTION,
        detail: format!("{count} of {} open slots wait for you; {ready} ready", limits.open),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Spec;

    fn item(n: u32, status: Status, since_ms: Ms) -> Item {
        Item {
            id: ItemId(n),
            spec: Spec::new(&format!("title of q{n}")),
            by: "person".to_string(),
            by_grade: Grade::Person,
            status,
            added_ms: since_ms,
            since_ms,
            attempts: 0,
            token: None,
            task: None,
            branch: None,
            host_used: None,
            why: format!("why of q{n}"),
            approved: true,
            held: None,
            version: 1,
        }
    }

    fn after(mut it: Item, deps: &[u32]) -> Item {
        it.spec.after = deps.iter().map(|&d| ItemId(d)).collect();
        it
    }

    fn state(items: Vec<Item>) -> State {
        let next_id = items.iter().map(|i| i.id.0).max().unwrap_or(0);
        State { items, next_id, ..State::default() }
    }

    fn brake(grade: Grade, reason: &str) -> Brake {
        Brake { grade, by: "kim".to_string(), reason: reason.to_string(), at_ms: 500 }
    }

    fn limits(open: u32) -> Limits {
        Limits { open, ..Limits::default() }
    }

    fn whats(ds: &[Decision]) -> Vec<&'static str> {
        ds.iter().map(|d| d.what).collect()
    }

    const PERSON_STATUSES: [(Status, &str); 9] = [
        (Status::Waiting(Wait::Asks), "answer it in its tab"),
        (Status::Waiting(Wait::Held), "start it (click or Enter)"),
        (Status::Waiting(Wait::NoTurnYet), "open its tab: a start-up question?"),
        (Status::Waiting(Wait::Blocked), "read BLOCKERS; send, accept or cancel"),
        (Status::Waiting(Wait::NeedsReview), "review; accept or send"),
        (Status::Waiting(Wait::NoReport), "read its last turn; send, accept or cancel"),
        (Status::Stopped(Stop::StartRefused), "fix the cause, then requeue or cancel"),
        (Status::Stopped(Stop::Lost), "restore its tab, or requeue or cancel"),
        (Status::Stopped(Stop::GaveUp), "cancel, skip, or raise orch-max-attempts and requeue"),
    ];

    const MOVING_STATUSES: [Status; 7] = [
        Status::Running,
        Status::Background,
        Status::Starting,
        Status::Ready,
        Status::Done,
        Status::Cancelled,
        Status::Skipped,
    ];

    #[test]
    fn every_waiting_and_stopped_item_is_listed_with_its_word_and_action() {
        for (status, action) in PERSON_STATUSES {
            let s = state(vec![item(1, status, 10)]);
            let ds = list(&s, &limits(6), 1000);
            assert_eq!(ds.len(), 1, "{}", status.word());
            assert_eq!(ds[0].item, Some(ItemId(1)));
            assert_eq!(ds[0].what, status.word());
            assert_eq!(ds[0].action, action);
            assert_eq!(ds[0].since_ms, 10);
        }
    }

    #[test]
    fn the_action_table_covers_exactly_the_statuses_for_the_person() {
        for status in Status::ALL {
            assert_eq!(action_for(status).is_some(), status.for_person(), "{}", status.word());
        }
    }

    #[test]
    fn a_refused_start_shows_its_reason_and_other_items_show_their_title() {
        let s = state(vec![item(1, Status::Stopped(Stop::StartRefused), 10), item(2, Status::Stopped(Stop::Lost), 20)]);
        let ds = list(&s, &limits(6), 1000);
        assert_eq!(ds[0].detail, "why of q1");
        assert_eq!(ds[1].detail, "title of q2");
    }

    #[test]
    fn items_the_runner_moves_by_itself_are_never_listed() {
        for status in MOVING_STATUSES {
            let s = state(vec![item(1, status, 10)]);
            assert!(list(&s, &limits(6), 1000).is_empty(), "{}", status.word());
        }
    }

    #[test]
    fn a_ready_item_waiting_for_an_active_slot_a_resource_or_the_budget_is_not_listed() {
        let mut heavy = item(4, Status::Ready, 40);
        heavy.spec.needs = vec![crate::model::Need { resource: "heavy".to_string(), units: 2 }];
        let mut s = state(vec![item(1, Status::Running, 10), item(2, Status::Running, 20), item(3, Status::Ready, 30)]);
        s.items.push(heavy);
        s.starts_ms = vec![0; 20];
        let l = Limits { active: 2, per_hour: 1, ..Limits::default() };
        assert!(list(&s, &l, 1000).is_empty());
    }

    #[test]
    fn a_pending_item_whose_dependencies_can_still_finish_is_not_listed() {
        for dep in [Status::Pending, Status::Ready, Status::Starting, Status::Running, Status::Background] {
            let s = state(vec![item(1, dep, 10), after(item(2, Status::Pending, 20), &[1])]);
            assert!(list(&s, &limits(6), 1000).is_empty(), "{}", dep.word());
        }
    }

    #[test]
    fn a_pending_item_after_a_cancelled_dependency_is_stuck() {
        let s = state(vec![item(3, Status::Cancelled, 10), after(item(5, Status::Pending, 20), &[3])]);
        let ds = list(&s, &limits(6), 1000);
        assert_eq!(
            ds,
            vec![Decision {
                item: Some(ItemId(5)),
                what: "stuck_dep",
                since_ms: 20,
                action: "edit its after list or cancel",
                detail: "after q3 (cancelled)".to_string(),
            }]
        );
    }

    #[test]
    fn a_stuck_item_names_every_cancelled_or_stopped_dependency_in_after_order() {
        let s = state(vec![
            item(1, Status::Done, 1),
            item(2, Status::Stopped(Stop::Lost), 30),
            item(3, Status::Cancelled, 40),
            after(item(4, Status::Pending, 5), &[3, 1, 2]),
        ]);
        let ds = list(&s, &limits(6), 1000);
        let stuck: Vec<&Decision> = ds.iter().filter(|d| d.what == STUCK_DEP).collect();
        assert_eq!(stuck.len(), 1);
        assert_eq!(stuck[0].detail, "after q3 (cancelled), q2 (lost)");
        assert_eq!(stuck[0].since_ms, 30);
    }

    #[test]
    fn a_stuck_item_dates_from_when_it_first_got_stuck() {
        let s = state(vec![item(1, Status::Cancelled, 10), after(item(2, Status::Pending, 50), &[1])]);
        assert_eq!(list(&s, &limits(6), 1000)[0].since_ms, 50);
        let s = state(vec![item(1, Status::Cancelled, 70), after(item(2, Status::Pending, 50), &[1])]);
        assert_eq!(list(&s, &limits(6), 1000)[0].since_ms, 70);
    }

    #[test]
    fn a_brake_is_listed_only_when_the_person_set_it() {
        for grade in Grade::ALL {
            let mut s = state(vec![]);
            s.brake = Some(brake(grade, "lunch"));
            let ds = list(&s, &limits(6), 1000);
            if grade == Grade::Person {
                assert_eq!(
                    ds,
                    vec![Decision {
                        item: None,
                        what: "paused",
                        since_ms: 500,
                        action: "resume",
                        detail: "kim: lunch".to_string(),
                    }]
                );
            } else {
                assert!(ds.is_empty(), "{}", grade.word());
            }
        }
    }

    #[test]
    fn a_brake_of_an_outside_tool_is_listed_in_each_of_its_grades() {
        for grade in [Grade::Propose, Grade::Plan] {
            let mut s = state(Vec::new());
            s.brake = Some(Brake { by: format!("{OUTSIDE}review"), ..brake(grade, "main is red") });
            let ds = list(&s, &limits(6), 1000);
            assert_eq!(whats(&ds), vec![PAUSED]);
            assert_eq!(ds[0].detail, "mcp-review: main is red");
        }
    }

    #[test]
    fn a_brake_without_a_reason_names_who_set_it() {
        let mut s = state(vec![]);
        s.brake = Some(brake(Grade::Person, ""));
        assert_eq!(list(&s, &limits(6), 1000)[0].detail, "kim");
    }

    fn waiting_full(n: u32, ready: u32) -> Vec<Item> {
        let mut items: Vec<Item> = (1..=n).map(|i| item(i, Status::Waiting(Wait::Asks), u64::from(i) * 10)).collect();
        items.extend((1..=ready).map(|r| item(n + r, Status::Ready, 5)));
        items
    }

    #[test]
    fn open_slots_all_waiting_with_ready_items_are_one_entry_without_item() {
        let s = state(waiting_full(6, 2));
        let ds = list(&s, &limits(6), 1000);
        let full: Vec<&Decision> = ds.iter().filter(|d| d.what == OPEN_FULL).collect();
        assert_eq!(full.len(), 1);
        assert_eq!(full[0].item, None);
        assert_eq!(full[0].detail, "6 of 6 open slots wait for you; 2 ready");
        assert_eq!(full[0].action, OPEN_FULL_ACTION);
        assert_eq!(full[0].since_ms, 60);
        assert_eq!(ds.last().map(|d| d.what), Some(OPEN_FULL));
    }

    #[test]
    fn open_full_is_not_listed_without_ready_items() {
        let s = state(waiting_full(6, 0));
        assert!(!whats(&list(&s, &limits(6), 1000)).contains(&OPEN_FULL));
    }

    #[test]
    fn open_full_is_not_listed_while_a_slot_is_free() {
        let s = state(waiting_full(5, 2));
        assert!(!whats(&list(&s, &limits(6), 1000)).contains(&OPEN_FULL));
    }

    #[test]
    fn open_full_is_not_listed_while_an_open_item_moves_by_itself() {
        for moving in [Status::Starting, Status::Running, Status::Background] {
            let mut items = waiting_full(6, 2);
            items[2].status = moving;
            let s = state(items);
            assert!(!whats(&list(&s, &limits(6), 1000)).contains(&OPEN_FULL), "{}", moving.word());
        }
    }

    #[test]
    fn stopped_items_do_not_hold_open_slots_so_they_do_not_make_open_full() {
        let mut items = waiting_full(6, 2);
        items[0].status = Status::Stopped(Stop::Lost);
        let s = state(items);
        assert!(!whats(&list(&s, &limits(6), 1000)).contains(&OPEN_FULL));
    }

    #[test]
    fn open_full_is_still_listed_when_lowered_limits_leave_more_waiting_than_slots() {
        let s = state(waiting_full(4, 1));
        let ds = list(&s, &limits(3), 1000);
        let full: Vec<&Decision> = ds.iter().filter(|d| d.what == OPEN_FULL).collect();
        assert_eq!(full[0].detail, "4 of 3 open slots wait for you; 1 ready");
    }

    #[test]
    fn a_zero_open_limit_with_nothing_open_is_not_listed_as_open_full() {
        let s = state(vec![item(1, Status::Ready, 5)]);
        assert!(list(&s, &limits(0), 1000).is_empty());
    }

    #[test]
    fn entries_are_ordered_by_since_then_item_with_itemless_entries_last() {
        let mut s = state(vec![
            item(4, Status::Waiting(Wait::Blocked), 30),
            item(2, Status::Waiting(Wait::Asks), 30),
            item(1, Status::Stopped(Stop::Lost), 90),
            item(3, Status::Waiting(Wait::Held), 10),
            item(5, Status::Ready, 1),
        ]);
        s.brake = Some(Brake { grade: Grade::Person, by: "kim".to_string(), reason: String::new(), at_ms: 0 });
        let ds = list(&s, &limits(3), 1000);
        let order: Vec<Option<ItemId>> = ds.iter().map(|d| d.item).collect();
        assert_eq!(order, vec![Some(ItemId(3)), Some(ItemId(2)), Some(ItemId(4)), Some(ItemId(1)), None, None]);
        assert_eq!(whats(&ds[4..]), vec![PAUSED, OPEN_FULL]);
    }

    #[test]
    fn the_order_of_the_items_in_the_state_does_not_matter() {
        let items = vec![
            item(1, Status::Waiting(Wait::NoReport), 40),
            item(2, Status::Cancelled, 10),
            after(item(3, Status::Pending, 40), &[2]),
            item(4, Status::Stopped(Stop::StartRefused), 20),
            item(5, Status::Waiting(Wait::Asks), 40),
        ];
        let reference = list(&state(items.clone()), &limits(6), 1000);
        let mut shuffled = items;
        for k in 0..10 {
            shuffled.rotate_left(k % 3 + 1);
            shuffled.swap(0, 4 - k % 4);
            assert_eq!(list(&state(shuffled.clone()), &limits(6), 1000), reference);
        }
    }

    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self, n: usize) -> usize {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(self.0 >> 33).unwrap() % n
        }
    }

    fn generated(rng: &mut Lcg) -> (State, Limits) {
        let n = 1 + rng.next(8);
        let mut items = Vec::new();
        for k in 1..=n {
            let status = Status::ALL[rng.next(Status::ALL.len())];
            let mut it = item(u32::try_from(k).unwrap(), status, u64::try_from(rng.next(50)).unwrap());
            for d in 1..k {
                if rng.next(3) == 0 {
                    it.spec.after.push(ItemId(u32::try_from(d).unwrap()));
                }
            }
            items.push(it);
        }
        let mut s = state(items);
        if rng.next(3) == 0 {
            s.brake = Some(brake(Grade::ALL[rng.next(4)], "r"));
        }
        let l = limits(u32::try_from(rng.next(5)).unwrap());
        (s, l)
    }

    #[test]
    fn generated_states_list_exactly_the_items_only_the_person_can_move() {
        let mut rng = Lcg(7);
        for _ in 0..3000 {
            let (s, l) = generated(&mut rng);
            let ds = list(&s, &l, 1000);
            for d in ds.iter().filter(|d| d.item.is_some()) {
                let it = d.item.and_then(|id| s.item(id)).unwrap();
                let stuck = it.status == Status::Pending
                    && it.spec.after.iter().any(|a| s.item(*a).is_some_and(|x| stuck_dep_status(x.status)));
                assert!(it.status.for_person() || stuck, "{} listed", it.status.word());
                assert!(!MOVING_STATUSES.contains(&it.status));
            }
            for it in &s.items {
                let listed = ds.iter().filter(|d| d.item == Some(it.id)).count();
                let expect_stuck = it.status == Status::Pending
                    && it.spec.after.iter().any(|a| s.item(*a).is_some_and(|x| stuck_dep_status(x.status)));
                assert_eq!(listed, usize::from(it.status.for_person() || expect_stuck), "{}", it.status.word());
            }
            let ready = s.items.iter().any(|i| i.status == Status::Ready);
            let open = s.open(None);
            let all_waiting =
                s.items.iter().filter(|i| i.status.holds_open()).all(|i| matches!(i.status, Status::Waiting(_)));
            let expect_full = ready && open > 0 && open >= l.open && all_waiting;
            assert_eq!(whats(&ds).contains(&OPEN_FULL), expect_full);
            let expect_paused = s.brake.as_ref().is_some_and(|b| b.grade == Grade::Person);
            assert_eq!(whats(&ds).contains(&PAUSED), expect_paused);
            let keys: Vec<(bool, Ms, Option<ItemId>)> =
                ds.iter().map(|d| (d.item.is_none(), d.since_ms, d.item)).collect();
            let mut sorted = keys.clone();
            sorted.sort();
            assert_eq!(keys, sorted);
        }
    }

    #[test]
    fn a_ready_item_that_can_never_start_is_listed_with_the_reason() {
        let mut big = item(1, Status::Ready, 10);
        big.spec.needs = vec![crate::model::Need { resource: "heavy".to_string(), units: 3 }];
        let mut gpu = item(2, Status::Ready, 20);
        gpu.spec.needs = vec![crate::model::Need { resource: "gpu".to_string(), units: 1 }];
        let mut base = item(3, Status::Done, 5);
        base.branch = None;
        let mut dep = after(item(4, Status::Ready, 30), &[3]);
        dep.spec.base = crate::model::Base::After(ItemId(3));
        let s = state(vec![big, gpu, base, dep]);
        let ds = list(&s, &limits(6), 1000);
        let got: Vec<(Option<ItemId>, &str, &str, &str)> =
            ds.iter().map(|d| (d.item, d.what, d.action, d.detail.as_str())).collect();
        assert_eq!(
            got,
            vec![
                (Some(ItemId(1)), CANNOT_START, CANNOT_START_ACTION, "needs 3 heavy of a capacity of 2"),
                (Some(ItemId(2)), CANNOT_START, CANNOT_START_ACTION, "no resource gpu is configured"),
                (Some(ItemId(4)), CANNOT_START, CANNOT_START_ACTION, "base @q3: q3 ended without a branch"),
            ]
        );
        assert_eq!(ds[0].since_ms, 10);
        let mut branched = s.clone();
        branched.items[2].branch = Some("task/t3".to_string());
        assert_eq!(list(&branched, &limits(6), 1000).len(), 2);
        let roomy = Limits { resources: vec![("heavy".to_string(), 3), ("gpu".to_string(), 1)], ..limits(6) };
        assert!(list(&branched, &roomy, 1000).is_empty());
    }

    #[test]
    fn a_ready_item_that_can_never_start_stays_listed_while_the_runner_steps() {
        let mut big = item(1, Status::Ready, 10);
        big.spec.needs = vec![crate::model::Need { resource: "heavy".to_string(), units: 3 }];
        let mut s = state(vec![big]);
        let l = limits(6);
        for k in 0..5u64 {
            for op in crate::step::step(&s, &l, &[], &|_| true, 1000 + k) {
                crate::queue::apply(&mut s, &op).unwrap();
            }
        }
        assert_eq!(s.items[0].status, Status::Ready);
        assert_eq!(whats(&list(&s, &l, 2000)), vec![CANNOT_START]);
    }

    fn unapproved(mut it: Item) -> Item {
        it.approved = false;
        it.by = "llm".to_string();
        it.by_grade = Grade::Plan;
        it
    }

    #[test]
    fn every_unapproved_item_that_is_not_final_is_listed_for_approval() {
        let s = state(vec![
            unapproved(item(1, Status::Pending, 30)),
            unapproved(item(2, Status::Ready, 10)),
            unapproved(item(3, Status::Cancelled, 5)),
            unapproved(item(4, Status::Skipped, 5)),
            unapproved(item(5, Status::Done, 5)),
            item(6, Status::Ready, 1),
        ]);
        let ds = list(&s, &limits(6), 1000);
        let got: Vec<(Option<ItemId>, &str, &str, &str)> =
            ds.iter().map(|d| (d.item, d.what, d.action, d.detail.as_str())).collect();
        assert_eq!(
            got,
            vec![
                (Some(ItemId(2)), APPROVE, APPROVE_ACTION, "title of q2"),
                (Some(ItemId(1)), APPROVE, APPROVE_ACTION, "title of q1"),
            ]
        );
    }

    #[test]
    fn an_approval_is_listed_from_the_time_the_item_was_added() {
        let mut it = unapproved(item(1, Status::Ready, 900));
        it.added_ms = 100;
        let ds = list(&state(vec![it]), &limits(6), 1000);
        assert_eq!(ds[0].since_ms, 100);
    }

    #[test]
    fn an_unapproved_item_with_a_stuck_dependency_is_listed_for_both() {
        let s = state(vec![item(1, Status::Cancelled, 10), unapproved(after(item(2, Status::Pending, 20), &[1]))]);
        let ds = list(&s, &limits(6), 1000);
        assert_eq!(whats(&ds), vec![APPROVE, STUCK_DEP]);
    }

    #[test]
    fn a_held_item_is_never_listed() {
        for grade in [Grade::Plan, Grade::Person] {
            for status in [Status::Pending, Status::Ready] {
                let mut it = item(1, status, 10);
                it.held = Some(grade);
                assert!(list(&state(vec![it]), &limits(6), 1000).is_empty(), "{}", status.word());
            }
        }
    }

    #[test]
    fn a_gave_up_item_is_listed_with_its_reason() {
        let s = state(vec![item(1, Status::Stopped(Stop::GaveUp), 10)]);
        let ds = list(&s, &limits(6), 1000);
        assert_eq!(
            (ds[0].what, ds[0].action, ds[0].detail.as_str()),
            ("gave_up", "cancel, skip, or raise orch-max-attempts and requeue", "why of q1")
        );
    }

    #[test]
    fn a_skipped_dependency_counts_as_done_and_a_gave_up_one_is_stuck() {
        let s = state(vec![item(1, Status::Skipped, 10), after(item(2, Status::Pending, 20), &[1])]);
        assert!(list(&s, &limits(6), 1000).is_empty());
        let s = state(vec![item(1, Status::Stopped(Stop::GaveUp), 10), after(item(2, Status::Pending, 20), &[1])]);
        let ds = list(&s, &limits(6), 1000);
        assert_eq!(whats(&ds), vec!["gave_up", STUCK_DEP]);
        assert_eq!(ds[1].detail, "after q1 (gave_up)");
    }

    #[test]
    fn a_stop_by_the_plan_is_listed_because_only_the_person_lifts_it() {
        let mut s = state(Vec::new());
        s.brake = Some(brake(Grade::Plan, "stop"));
        assert_eq!(whats(&list(&s, &limits(6), 1000)), vec![PAUSED]);
        s.brake = Some(brake(Grade::Plan, "lunch"));
        assert!(list(&s, &limits(6), 1000).is_empty());
    }

    #[test]
    fn a_stop_by_the_person_is_listed_as_paused_with_its_reason() {
        let mut s = state(Vec::new());
        s.brake = Some(brake(Grade::Person, "stop"));
        let ds = list(&s, &limits(6), 1000);
        assert_eq!((ds[0].what, ds[0].action, ds[0].detail.as_str()), (PAUSED, PAUSED_ACTION, "kim: stop"));
    }
}
