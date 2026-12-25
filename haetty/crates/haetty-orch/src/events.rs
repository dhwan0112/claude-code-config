use crate::model::{ItemId, Op, Spec, State};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: &'static str,
    pub item: Option<ItemId>,
    pub fields: Vec<(&'static str, String)>,
}

impl Event {
    fn new(kind: &'static str, item: Option<ItemId>) -> Event {
        Event { kind, item, fields: Vec::new() }
    }

    fn with(mut self, key: &'static str, value: impl ToString) -> Event {
        self.fields.push((key, value.to_string()));
        self
    }

    pub fn field(&self, key: &str) -> Option<&str> {
        self.fields.iter().find(|(k, _)| *k == key).map(|(_, v)| v.as_str())
    }
}

pub fn of(before: &State, op: &Op, after: &State) -> Vec<Event> {
    let mut events: Vec<Event> = primary(before, op, after).into_iter().collect();
    events.extend(status_changes(before, op.item(), after));
    events
}

fn primary(before: &State, op: &Op, after: &State) -> Option<Event> {
    let event = match op {
        Op::Add { id, spec, grade, .. } => {
            spec_fields(Event::new("orch_added", Some(*id)), spec).with("grade", grade.word())
        }
        Op::Edit { id, spec, .. } => {
            let edited = spec_fields(Event::new("orch_edited", Some(*id)), spec);
            match after.item(*id) {
                Some(item) => edited.with("version", item.version),
                None => edited,
            }
        }
        Op::Cancel { id, .. } => Event::new("orch_cancelled", Some(*id)),
        Op::Accept { id, .. } => Event::new("orch_accepted", Some(*id)),
        Op::Requeue { id, max_attempts, .. } => {
            let requeued = Event::new("orch_requeued", Some(*id)).with("max_attempts", max_attempts);
            match before.item(*id) {
                Some(item) => requeued.with("attempts", item.attempts),
                None => requeued,
            }
        }
        Op::Approve { id, seen, .. } => {
            let approved = Event::new("orch_approved", Some(*id));
            match seen.or_else(|| after.item(*id).map(|i| i.version)) {
                Some(version) => approved.with("version", version),
                None => approved,
            }
        }
        Op::Hold { id, grade, .. } => Event::new("orch_held", Some(*id)).with("grade", grade.word()),
        Op::Unhold { id, grade, .. } => Event::new("orch_unheld", Some(*id)).with("grade", grade.word()),
        Op::Skip { id, .. } => Event::new("orch_skipped", Some(*id)),
        Op::Pause { grade, .. } => {
            let stop = after.brake.as_ref().is_some_and(|b| b.is_stop());
            Event::new("orch_paused", None).with("grade", grade.word()).with("stop", stop)
        }
        Op::Resume { grade, .. } => Event::new("orch_resumed", None).with("grade", grade.word()),
        Op::Starting { id, token, host, .. } => {
            let start = Event::new("orch_start", Some(*id)).with("token", token).with("host", host);
            match after.item(*id) {
                Some(item) => start.with("attempt", item.attempts),
                None => start,
            }
        }
        Op::Started { id, token, task, .. } => {
            Event::new("orch_started", Some(*id)).with("token", token).with("task", task)
        }
        Op::StartRefused { id, token, .. } => Event::new("orch_start_refused", Some(*id)).with("token", token),
        Op::Observed { .. } => return None,
        Op::Take { lease, resource, units, item, .. } => {
            Event::new("orch_lease", *item).with("lease", lease).with("resource", resource).with("units", units)
        }
        Op::Give { lease, .. } => {
            let item = before.leases.iter().find(|l| l.id == *lease).and_then(|l| l.item);
            Event::new("orch_release", item).with("lease", lease)
        }
    };
    Some(event)
}

fn spec_fields(event: Event, spec: &Spec) -> Event {
    let needs: Vec<String> = spec.needs.iter().map(|n| format!("{}:{}", n.resource, n.units)).collect();
    event
        .with("after", spec.after.len())
        .with("needs", needs.join(","))
        .with("priority", spec.priority)
        .with("start", spec.start.word())
        .with("accept", spec.accept.word())
}

fn status_changes(before: &State, first: Option<ItemId>, after: &State) -> Vec<Event> {
    let mut changed: Vec<(ItemId, &'static str, &'static str)> = after
        .items
        .iter()
        .filter_map(|now| {
            let was = before.item(now.id)?;
            (was.status != now.status).then(|| (now.id, was.status.word(), now.status.word()))
        })
        .collect();
    changed.sort_by_key(|&(id, _, _)| (Some(id) != first, id));
    changed
        .into_iter()
        .map(|(id, from, to)| Event::new("orch_status", Some(id)).with("from", from).with("to", to))
        .collect()
}

pub fn line(e: &Event) -> String {
    let mut out = String::from(e.kind);
    out.push('\t');
    if let Some(id) = e.item {
        out.push_str(&id.to_string());
    }
    for (key, value) in &e.fields {
        out.push('\t');
        out.push_str(key);
        out.push('=');
        out.push_str(&escape(value));
    }
    out
}

fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Accept, Base, Brake, Grade, Host, Item, Lease, Need, StartMode, Status, Stop, Wait, HOUR_MS};

    const MARKS: [&str; 11] = [
        "ZEBRA_TITLE",
        "QUOKKA_BRIEF",
        "DUGONG_BRIEF_TEXT",
        "/home/AXOLOTL_REPO",
        "NARWHAL_BASE_BRANCH",
        "PANGOLIN_BY",
        "OKAPI_WHY",
        "TAPIR_PAUSE_REASON",
        "WOMBAT_BRANCH",
        "CAPYBARA_REFUSAL",
        "MARMOT_BRAKER",
    ];

    fn spec(title: &str) -> Spec {
        Spec {
            title: format!("{title} ZEBRA_TITLE"),
            brief: "QUOKKA_BRIEF\nwith a second line".to_string(),
            brief_text: "DUGONG_BRIEF_TEXT\nsecond line".to_string(),
            repo: "/home/AXOLOTL_REPO".to_string(),
            base: Base::Branch("NARWHAL_BASE_BRANCH".to_string()),
            host: Host::Local,
            after: Vec::new(),
            needs: Vec::new(),
            priority: 0,
            accept: Accept::Auto,
            start: StartMode::Run,
        }
    }

    fn item(n: u32, status: Status) -> Item {
        Item {
            id: ItemId(n),
            spec: spec(&format!("item {n}")),
            by: "PANGOLIN_BY".to_string(),
            by_grade: Grade::Plan,
            status,
            added_ms: 10,
            since_ms: 10,
            attempts: 0,
            token: None,
            task: None,
            branch: None,
            host_used: None,
            why: "OKAPI_WHY".to_string(),
            approved: true,
            held: None,
            version: 1,
        }
    }

    fn state(items: Vec<Item>) -> State {
        let next_id = items.iter().map(|i| i.id.0).max().unwrap_or(0);
        State { items, next_id, ..State::default() }
    }

    fn set(s: &State, id: u32, status: Status) -> State {
        let mut s = s.clone();
        s.item_mut(ItemId(id)).unwrap().status = status;
        s.seq += 1;
        s
    }

    fn kinds(events: &[Event]) -> Vec<&'static str> {
        events.iter().map(|e| e.kind).collect()
    }

    fn assert_no_marks(events: &[Event]) {
        for e in events {
            let text = line(e);
            for mark in MARKS {
                assert!(!text.contains(mark), "{mark} leaked into {text}");
                for (_, v) in &e.fields {
                    assert!(!v.contains(mark), "{mark} leaked into a field of {}", e.kind);
                }
            }
        }
    }

    fn two_items() -> State {
        let mut q2 = item(2, Status::Pending);
        q2.spec.after = vec![ItemId(1)];
        state(vec![item(1, Status::Running), q2])
    }

    #[test]
    fn an_observed_done_reports_its_own_status_and_the_ready_dependent() {
        let before = two_items();
        let after = set(&set(&before, 1, Status::Done), 2, Status::Ready);
        let op = Op::Observed { id: ItemId(1), status: Status::Done, at_ms: 50 };
        let events = of(&before, &op, &after);
        assert_eq!(kinds(&events), vec!["orch_status", "orch_status"]);
        assert_eq!(events[0].item, Some(ItemId(1)));
        assert_eq!(events[0].field("from"), Some("running"));
        assert_eq!(events[0].field("to"), Some("done"));
        assert_eq!(events[1].item, Some(ItemId(2)));
        assert_eq!(events[1].field("from"), Some("pending"));
        assert_eq!(events[1].field("to"), Some("ready"));
    }

    #[test]
    fn the_op_item_status_comes_first_and_dependents_follow_in_id_order() {
        let mut q1 = item(1, Status::Pending);
        q1.spec.after = vec![ItemId(5)];
        let mut q3 = item(3, Status::Pending);
        q3.spec.after = vec![ItemId(5)];
        let before = state(vec![q3, q1, item(5, Status::Waiting(Wait::NeedsReview))]);
        let after = set(&set(&set(&before, 5, Status::Done), 1, Status::Ready), 3, Status::Ready);
        let op = Op::Accept { id: ItemId(5), at_ms: 70 };
        let events = of(&before, &op, &after);
        assert_eq!(kinds(&events), vec!["orch_accepted", "orch_status", "orch_status", "orch_status"]);
        let order: Vec<Option<ItemId>> = events.iter().map(|e| e.item).collect();
        assert_eq!(order, vec![Some(ItemId(5)), Some(ItemId(5)), Some(ItemId(1)), Some(ItemId(3))]);
        assert_eq!(events[1].field("from"), Some("needs_review"));
        assert_eq!(events[1].field("to"), Some("done"));
    }

    #[test]
    fn an_unchanged_status_gives_no_status_event() {
        let before = two_items();
        let after = before.clone();
        let op = Op::Observed { id: ItemId(1), status: Status::Running, at_ms: 50 };
        assert!(of(&before, &op, &after).is_empty());
    }

    #[test]
    fn an_add_reports_counts_words_and_needs_but_no_status_for_the_new_item() {
        let before = state(vec![item(1, Status::Running), item(2, Status::Done)]);
        let mut new_spec = spec("added");
        new_spec.after = vec![ItemId(1), ItemId(2)];
        new_spec.needs =
            vec![Need { resource: "heavy".to_string(), units: 1 }, Need { resource: "gpu".to_string(), units: 2 }];
        new_spec.priority = -3;
        new_spec.start = StartMode::Held;
        new_spec.accept = Accept::Review;
        let mut after = before.clone();
        after.items.push(Item { spec: new_spec.clone(), ..item(3, Status::Pending) });
        after.next_id = 3;
        let op =
            Op::Add { id: ItemId(3), spec: new_spec, by: "PANGOLIN_BY".to_string(), grade: Grade::Propose, at_ms: 5 };
        let events = of(&before, &op, &after);
        assert_eq!(kinds(&events), vec!["orch_added"]);
        let e = &events[0];
        assert_eq!(e.item, Some(ItemId(3)));
        assert_eq!(e.field("after"), Some("2"));
        assert_eq!(e.field("needs"), Some("heavy:1,gpu:2"));
        assert_eq!(e.field("priority"), Some("-3"));
        assert_eq!(e.field("start"), Some("held"));
        assert_eq!(e.field("accept"), Some("review"));
        assert_eq!(e.field("grade"), Some("propose"));
        assert_eq!(
            line(e),
            "orch_added\tq3\tafter=2\tneeds=heavy:1,gpu:2\tpriority=-3\tstart=held\taccept=review\tgrade=propose"
        );
    }

    #[test]
    fn an_add_without_needs_gives_an_empty_needs_field() {
        let before = State::default();
        let mut after = state(vec![item(1, Status::Ready)]);
        after.seq = 1;
        let op = Op::Add { id: ItemId(1), spec: spec("plain"), by: "x".to_string(), grade: Grade::Person, at_ms: 1 };
        let events = of(&before, &op, &after);
        assert_eq!(events[0].field("needs"), Some(""));
        assert_eq!(events[0].field("after"), Some("0"));
        assert_eq!(events[0].field("grade"), Some("person"));
    }

    #[test]
    fn an_edit_reports_the_derived_spec_fields_and_the_new_version_only() {
        let before = state(vec![item(1, Status::Done), item(2, Status::Ready)]);
        let mut edited = spec("edited");
        edited.after = vec![ItemId(1)];
        edited.priority = 4;
        let mut after = before.clone();
        after.item_mut(ItemId(2)).unwrap().spec = edited.clone();
        after.item_mut(ItemId(2)).unwrap().version = 2;
        let op = Op::Edit { id: ItemId(2), spec: edited, at_ms: 9 };
        let events = of(&before, &op, &after);
        assert_eq!(kinds(&events), vec!["orch_edited"]);
        assert_eq!(events[0].item, Some(ItemId(2)));
        assert_eq!(events[0].field("after"), Some("1"));
        assert_eq!(events[0].field("priority"), Some("4"));
        assert_eq!(events[0].field("grade"), None);
        assert_eq!(events[0].field("version"), Some("2"));
        assert_eq!(line(&events[0]), "orch_edited\tq2\tafter=1\tneeds=\tpriority=4\tstart=run\taccept=auto\tversion=2");
    }

    #[test]
    fn an_edit_that_makes_an_item_pending_reports_the_status_change() {
        let before = state(vec![item(1, Status::Running), item(2, Status::Ready)]);
        let mut edited = spec("edited");
        edited.after = vec![ItemId(1)];
        let mut after = set(&before, 2, Status::Pending);
        after.item_mut(ItemId(2)).unwrap().spec = edited.clone();
        let op = Op::Edit { id: ItemId(2), spec: edited, at_ms: 9 };
        let events = of(&before, &op, &after);
        assert_eq!(kinds(&events), vec!["orch_edited", "orch_status"]);
        assert_eq!(events[1].field("from"), Some("ready"));
        assert_eq!(events[1].field("to"), Some("pending"));
    }

    #[test]
    fn a_cancel_reports_cancelled_and_its_status() {
        let before = state(vec![item(1, Status::Running)]);
        let after = set(&before, 1, Status::Cancelled);
        let events = of(&before, &Op::Cancel { id: ItemId(1), at_ms: 3 }, &after);
        assert_eq!(kinds(&events), vec!["orch_cancelled", "orch_status"]);
        assert!(events[0].fields.is_empty());
        assert_eq!(events[1].field("to"), Some("cancelled"));
    }

    #[test]
    fn a_requeue_reports_requeued_and_its_status() {
        let before = state(vec![item(1, Status::Stopped(Stop::Lost))]);
        let after = set(&before, 1, Status::Ready);
        let events = of(&before, &Op::Requeue { id: ItemId(1), max_attempts: u32::MAX, at_ms: 3 }, &after);
        assert_eq!(kinds(&events), vec!["orch_requeued", "orch_status"]);
        assert_eq!(events[1].field("from"), Some("lost"));
        assert_eq!(events[1].field("to"), Some("ready"));
    }

    #[test]
    fn a_starting_reports_token_host_and_attempt_from_the_after_state() {
        let before = state(vec![item(1, Status::Ready)]);
        let mut after = set(&before, 1, Status::Starting);
        let started = after.item_mut(ItemId(1)).unwrap();
        started.attempts = 2;
        started.token = Some(7);
        started.host_used = Some("pauli".to_string());
        after.next_token = 7;
        let op = Op::Starting { id: ItemId(1), token: 7, host: "pauli".to_string(), at_ms: HOUR_MS };
        let events = of(&before, &op, &after);
        assert_eq!(kinds(&events), vec!["orch_start", "orch_status"]);
        assert_eq!(line(&events[0]), "orch_start\tq1\ttoken=7\thost=pauli\tattempt=2");
        assert_eq!(line(&events[1]), "orch_status\tq1\tfrom=ready\tto=starting");
    }

    #[test]
    fn a_started_reports_the_task_id_but_not_the_branch() {
        let before = state(vec![item(1, Status::Starting)]);
        let mut after = before.clone();
        let started = after.item_mut(ItemId(1)).unwrap();
        started.task = Some("t12".to_string());
        started.branch = Some("WOMBAT_BRANCH".to_string());
        let op = Op::Started {
            id: ItemId(1),
            token: 7,
            task: "t12".to_string(),
            branch: "WOMBAT_BRANCH".to_string(),
            at_ms: 4,
        };
        let events = of(&before, &op, &after);
        assert_eq!(kinds(&events), vec!["orch_started"]);
        assert_eq!(line(&events[0]), "orch_started\tq1\ttoken=7\ttask=t12");
        assert_no_marks(&events);
    }

    #[test]
    fn a_start_refused_reports_the_token_but_not_the_reason() {
        let before = state(vec![item(1, Status::Starting)]);
        let mut after = set(&before, 1, Status::Stopped(Stop::StartRefused));
        after.item_mut(ItemId(1)).unwrap().why = "CAPYBARA_REFUSAL".to_string();
        let op = Op::StartRefused { id: ItemId(1), token: 7, why: "CAPYBARA_REFUSAL".to_string(), at_ms: 4 };
        let events = of(&before, &op, &after);
        assert_eq!(kinds(&events), vec!["orch_start_refused", "orch_status"]);
        assert_eq!(line(&events[0]), "orch_start_refused\tq1\ttoken=7");
        assert_eq!(events[1].field("to"), Some("start_refused"));
        assert_no_marks(&events);
    }

    #[test]
    fn a_pause_reports_only_the_grade_with_no_item() {
        let before = State::default();
        let mut after = before.clone();
        after.brake = Some(Brake {
            grade: Grade::Plan,
            by: "MARMOT_BRAKER".to_string(),
            reason: "TAPIR_PAUSE_REASON".to_string(),
            at_ms: 1,
        });
        let op = Op::Pause {
            grade: Grade::Plan,
            by: "MARMOT_BRAKER".to_string(),
            reason: "TAPIR_PAUSE_REASON".to_string(),
            at_ms: 1,
        };
        let events = of(&before, &op, &after);
        assert_eq!(kinds(&events), vec!["orch_paused"]);
        assert_eq!(line(&events[0]), "orch_paused\t\tgrade=plan\tstop=false");
        assert_no_marks(&events);
    }

    #[test]
    fn a_resume_reports_the_grade_with_no_item() {
        let brake = Brake { grade: Grade::Plan, by: "MARMOT_BRAKER".to_string(), reason: String::new(), at_ms: 1 };
        let before = State { brake: Some(brake), ..State::default() };
        let after = State::default();
        let events = of(&before, &Op::Resume { grade: Grade::Person, at_ms: 2 }, &after);
        assert_eq!(kinds(&events), vec!["orch_resumed"]);
        assert_eq!(line(&events[0]), "orch_resumed\t\tgrade=person");
    }

    #[test]
    fn a_take_reports_lease_resource_units_and_its_item() {
        let before = state(vec![item(3, Status::Running)]);
        let mut after = before.clone();
        let lease =
            Lease { id: 1, resource: "heavy".to_string(), units: 1, item: Some(ItemId(3)), pid: 4242, since_ms: 5 };
        after.leases.push(lease);
        after.next_lease = 1;
        let op =
            Op::Take { lease: 1, resource: "heavy".to_string(), units: 1, item: Some(ItemId(3)), pid: 4242, at_ms: 5 };
        let events = of(&before, &op, &after);
        assert_eq!(kinds(&events), vec!["orch_lease"]);
        assert_eq!(line(&events[0]), "orch_lease\tq3\tlease=1\tresource=heavy\tunits=1");
    }

    #[test]
    fn a_take_without_item_has_an_empty_item_column() {
        let op = Op::Take { lease: 2, resource: "heavy".to_string(), units: 2, item: None, pid: 1, at_ms: 5 };
        let events = of(&State::default(), &op, &State::default());
        assert_eq!(line(&events[0]), "orch_lease\t\tlease=2\tresource=heavy\tunits=2");
    }

    #[test]
    fn a_give_reports_the_lease_and_the_item_it_held() {
        let mut before = state(vec![item(3, Status::Running)]);
        before.leases.push(Lease {
            id: 4,
            resource: "heavy".to_string(),
            units: 1,
            item: Some(ItemId(3)),
            pid: 4242,
            since_ms: 5,
        });
        let mut after = before.clone();
        after.leases.clear();
        let events = of(&before, &Op::Give { lease: 4, at_ms: 6 }, &after);
        assert_eq!(kinds(&events), vec!["orch_release"]);
        assert_eq!(line(&events[0]), "orch_release\tq3\tlease=4");
        let unknown = of(&after, &Op::Give { lease: 9, at_ms: 6 }, &after);
        assert_eq!(line(&unknown[0]), "orch_release\t\tlease=9");
    }

    #[test]
    fn line_escapes_tabs_newlines_carriage_returns_and_backslashes_in_values() {
        let e = Event {
            kind: "orch_lease",
            item: Some(ItemId(7)),
            fields: vec![("resource", "a\tb\nc\\d\re".to_string()), ("units", "1".to_string())],
        };
        let text = line(&e);
        assert_eq!(text, "orch_lease\tq7\tresource=a\\tb\\nc\\\\d\\re\tunits=1");
        assert!(!text.contains('\n'));
        assert_eq!(text.split('\t').count(), 4);
    }

    #[test]
    fn line_of_an_event_without_fields_ends_with_the_item_column() {
        let e = Event { kind: "orch_cancelled", item: Some(ItemId(2)), fields: Vec::new() };
        assert_eq!(line(&e), "orch_cancelled\tq2");
        let none = Event { kind: "orch_resumed", item: None, fields: Vec::new() };
        assert_eq!(line(&none), "orch_resumed\t");
    }

    #[test]
    fn no_event_of_any_op_carries_free_text_from_specs_names_or_reasons() {
        let mut before = state(vec![
            item(1, Status::Running),
            item(2, Status::Pending),
            item(3, Status::Ready),
            item(4, Status::Starting),
            item(5, Status::Stopped(Stop::Lost)),
            item(6, Status::Waiting(Wait::Blocked)),
        ]);
        before.item_mut(ItemId(2)).unwrap().spec.after = vec![ItemId(1)];
        for i in &mut before.items {
            i.branch = Some("WOMBAT_BRANCH".to_string());
            i.spec.base = Base::Branch("NARWHAL_BASE_BRANCH".to_string());
        }
        before.brake = Some(Brake {
            grade: Grade::Person,
            by: "MARMOT_BRAKER".to_string(),
            reason: "TAPIR_PAUSE_REASON".to_string(),
            at_ms: 1,
        });
        before.leases.push(Lease {
            id: 1,
            resource: "heavy".to_string(),
            units: 1,
            item: Some(ItemId(1)),
            pid: 9,
            since_ms: 1,
        });
        let mut rich = spec("rich");
        rich.after = vec![ItemId(1)];
        rich.needs = vec![Need { resource: "heavy".to_string(), units: 1 }];
        let ops = vec![
            Op::Add { id: ItemId(7), spec: rich.clone(), by: "PANGOLIN_BY".to_string(), grade: Grade::Plan, at_ms: 2 },
            Op::Edit { id: ItemId(3), spec: rich, at_ms: 2 },
            Op::Cancel { id: ItemId(6), at_ms: 2 },
            Op::Accept { id: ItemId(6), at_ms: 2 },
            Op::Requeue { id: ItemId(5), max_attempts: u32::MAX, at_ms: 2 },
            Op::Pause {
                grade: Grade::Person,
                by: "MARMOT_BRAKER".to_string(),
                reason: "TAPIR_PAUSE_REASON".to_string(),
                at_ms: 2,
            },
            Op::Resume { grade: Grade::Person, at_ms: 2 },
            Op::Starting { id: ItemId(3), token: 1, host: "local".to_string(), at_ms: 2 },
            Op::Started {
                id: ItemId(4),
                token: 1,
                task: "t12".to_string(),
                branch: "WOMBAT_BRANCH".to_string(),
                at_ms: 2,
            },
            Op::StartRefused { id: ItemId(4), token: 1, why: "CAPYBARA_REFUSAL OKAPI_WHY".to_string(), at_ms: 2 },
            Op::Observed { id: ItemId(1), status: Status::Done, at_ms: 2 },
            Op::Take { lease: 2, resource: "heavy".to_string(), units: 1, item: Some(ItemId(1)), pid: 9, at_ms: 2 },
            Op::Give { lease: 1, at_ms: 2 },
            Op::Approve { id: ItemId(3), seen: Some(1), at_ms: 2 },
            Op::Hold { id: ItemId(3), grade: Grade::Plan, at_ms: 2 },
            Op::Unhold { id: ItemId(3), grade: Grade::Person, at_ms: 2 },
            Op::Skip { id: ItemId(6), at_ms: 2 },
        ];
        let mut after = before.clone();
        for (n, status) in [(1, Status::Done), (2, Status::Ready), (4, Status::Stopped(Stop::StartRefused))] {
            after = set(&after, n, status);
        }
        after.items.push(Item { spec: spec("seven"), ..item(7, Status::Pending) });
        let mut seen = Vec::new();
        for op in &ops {
            let events = of(&before, op, &after);
            assert!(!events.is_empty(), "{} gave no event", op.kind());
            assert_no_marks(&events);
            seen.extend(events.iter().map(|e| e.kind));
        }
        for kind in [
            "orch_added",
            "orch_status",
            "orch_start",
            "orch_started",
            "orch_start_refused",
            "orch_paused",
            "orch_resumed",
            "orch_lease",
            "orch_release",
            "orch_edited",
            "orch_cancelled",
            "orch_accepted",
            "orch_requeued",
            "orch_approved",
            "orch_held",
            "orch_unheld",
            "orch_skipped",
        ] {
            assert!(seen.contains(&kind), "{kind} never emitted");
        }
    }

    #[test]
    fn approve_hold_unhold_and_skip_report_ids_grades_and_versions_only() {
        let before = state(vec![item(1, Status::Ready), item(2, Status::Pending)]);
        let mut held = before.clone();
        held.item_mut(ItemId(1)).unwrap().held = Some(Grade::Plan);
        let cases = [
            (Op::Approve { id: ItemId(1), seen: Some(4), at_ms: 2 }, "orch_approved\tq1\tversion=4"),
            (Op::Approve { id: ItemId(1), seen: None, at_ms: 2 }, "orch_approved\tq1\tversion=1"),
            (Op::Hold { id: ItemId(1), grade: Grade::Plan, at_ms: 2 }, "orch_held\tq1\tgrade=plan"),
            (Op::Unhold { id: ItemId(1), grade: Grade::Person, at_ms: 2 }, "orch_unheld\tq1\tgrade=person"),
        ];
        for (op, want) in cases {
            let events = of(&before, &op, &held);
            assert_eq!(events.iter().map(line).collect::<Vec<_>>(), vec![want.to_string()]);
            assert_no_marks(&events);
        }
        let mut skipped = set(&before, 1, Status::Skipped);
        skipped = set(&skipped, 2, Status::Ready);
        let events = of(&before, &Op::Skip { id: ItemId(1), at_ms: 2 }, &skipped);
        assert_eq!(
            events.iter().map(line).collect::<Vec<_>>(),
            vec![
                "orch_skipped\tq1".to_string(),
                "orch_status\tq1\tfrom=ready\tto=skipped".to_string(),
                "orch_status\tq2\tfrom=pending\tto=ready".to_string(),
            ]
        );
    }

    #[test]
    fn a_stop_is_marked_on_its_pause_without_the_reason_text() {
        let before = state(Vec::new());
        let mut after = before.clone();
        after.brake = Some(Brake {
            grade: Grade::Person,
            by: "MARMOT_BRAKER".to_string(),
            reason: crate::model::STOP_REASON.to_string(),
            at_ms: 1,
        });
        let op = Op::Pause {
            grade: Grade::Person,
            by: "MARMOT_BRAKER".to_string(),
            reason: crate::model::STOP_REASON.to_string(),
            at_ms: 1,
        };
        assert_eq!(
            of(&before, &op, &after).iter().map(line).collect::<Vec<_>>(),
            vec!["orch_paused\t\tgrade=person\tstop=true"]
        );
    }

    #[test]
    fn a_requeue_reports_the_attempts_and_the_limit_and_a_give_up_as_a_status() {
        let mut before = state(vec![item(1, Status::Stopped(Stop::Lost))]);
        before.item_mut(ItemId(1)).unwrap().attempts = 3;
        let after = set(&before, 1, Status::Stopped(Stop::GaveUp));
        let events = of(&before, &Op::Requeue { id: ItemId(1), max_attempts: 3, at_ms: 2 }, &after);
        assert_eq!(
            events.iter().map(line).collect::<Vec<_>>(),
            vec![
                "orch_requeued\tq1\tmax_attempts=3\tattempts=3".to_string(),
                "orch_status\tq1\tfrom=lost\tto=gave_up".to_string(),
            ]
        );
    }
}
