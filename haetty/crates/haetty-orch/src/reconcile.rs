use crate::model::{Accept, Item, Limits, Ms, Op, Seen, State, Status, Stop, Wait, Word, Worker};

pub fn status_for(item: &Item, worker: &Worker, limits: &Limits, now: Ms) -> Option<Status> {
    let grace_over = now >= item.since_ms.saturating_add(limits.start_grace_ms);
    unless_same(item, target(item, worker, grace_over))
}

pub fn observe(state: &State, seen: &[Seen], limits: &Limits, now: Ms) -> Vec<Op> {
    ops_in_id_order(state, seen, now, |item, worker| status_for(item, worker, limits, now))
}

pub fn recover(state: &State, seen: &[Seen], limits: &Limits, now: Ms) -> Vec<Op> {
    ops_in_id_order(state, seen, now, |item, worker| recovered(item, worker, limits))
}

fn recovered(item: &Item, worker: &Worker, limits: &Limits) -> Option<Status> {
    let wanted = match (item.status, worker) {
        (Status::Starting, Worker::NoRecord) if item.task.is_none() && item.attempts >= limits.max_attempts => {
            Some(Status::Stopped(Stop::GaveUp))
        }
        (Status::Starting, Worker::NoRecord) if item.task.is_none() => Some(Status::Ready),
        (Status::Starting, Worker::Gone) => Some(Status::Stopped(Stop::Lost)),
        _ => target(item, worker, false),
    };
    unless_same(item, wanted)
}

fn ops_in_id_order(state: &State, seen: &[Seen], now: Ms, rule: impl Fn(&Item, &Worker) -> Option<Status>) -> Vec<Op> {
    let mut items: Vec<&Item> = state.items.iter().collect();
    items.sort_by_key(|i| i.id);
    items
        .into_iter()
        .filter_map(|item| {
            let worker = &seen.iter().find(|s| s.id == item.id)?.worker;
            rule(item, worker).map(|status| Op::Observed { id: item.id, status, at_ms: now })
        })
        .collect()
}

fn unless_same(item: &Item, wanted: Option<Status>) -> Option<Status> {
    wanted.filter(|s| *s != item.status)
}

fn target(item: &Item, worker: &Worker, grace_over: bool) -> Option<Status> {
    match item.status {
        Status::Pending | Status::Ready | Status::Done | Status::Cancelled | Status::Skipped => return None,
        _ => {}
    }
    let stopped = matches!(item.status, Status::Stopped(_));
    let starting = item.status == Status::Starting;
    match worker {
        Worker::Alive { word, turns } => alive(item, *word, *turns, grace_over),
        Worker::Gone if stopped || (starting && item.task.is_none()) => None,
        Worker::NoRecord if stopped || (starting && item.task.is_none()) => None,
        Worker::Gone | Worker::NoRecord => Some(Status::Stopped(Stop::Lost)),
    }
}

fn alive(item: &Item, word: Word, turns: u32, grace_over: bool) -> Option<Status> {
    Some(match word {
        Word::Running => Status::Running,
        Word::Background => Status::Background,
        Word::Asks => Status::Waiting(Wait::Asks),
        Word::Held => Status::Waiting(Wait::Held),
        Word::Blocked => Status::Waiting(Wait::Blocked),
        Word::NeedsReview => Status::Waiting(Wait::NeedsReview),
        Word::Verified if item.spec.accept == Accept::Auto => Status::Done,
        Word::Verified => Status::Waiting(Wait::NeedsReview),
        Word::NoReport if turns > 0 => Status::Waiting(Wait::NoReport),
        Word::NoReport if item.status == Status::Starting && !grace_over => return None,
        Word::NoReport => Status::Waiting(Wait::NoTurnYet),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Grade, ItemId, Spec};

    const SINCE: Ms = 50_000;

    fn item(id: u32, status: Status, accept: Accept, task: bool) -> Item {
        let mut spec = Spec::new("work");
        spec.accept = accept;
        let started = !matches!(status, Status::Pending | Status::Ready);
        Item {
            id: ItemId(id),
            spec,
            by: "person".to_string(),
            by_grade: Grade::Person,
            status,
            added_ms: 1_000,
            since_ms: SINCE,
            attempts: u32::from(started),
            token: started.then_some(u64::from(id)),
            task: task.then(|| format!("t{id}")),
            branch: task.then(|| format!("haetty/t{id}")),
            host_used: started.then(|| "local".to_string()),
            why: String::new(),
            approved: true,
            held: None,
            version: 1,
        }
    }

    fn started(status: Status) -> Item {
        item(1, status, Accept::Auto, true)
    }

    fn limits() -> Limits {
        Limits::default()
    }

    fn late() -> Ms {
        SINCE + limits().start_grace_ms + 1
    }

    fn early() -> Ms {
        SINCE + 1
    }

    fn started_statuses() -> Vec<Status> {
        Status::ALL.into_iter().filter(|s| !matches!(s, Status::Pending | Status::Ready) && !s.is_final()).collect()
    }

    fn live_statuses() -> Vec<Status> {
        started_statuses().into_iter().filter(|s| !matches!(s, Status::Stopped(_))).collect()
    }

    fn all_workers() -> Vec<Worker> {
        let mut workers = vec![Worker::NoRecord, Worker::Gone];
        for word in Word::ALL {
            for turns in [0, 1, 7] {
                workers.push(Worker::Alive { word, turns });
            }
        }
        workers
    }

    fn expect_for_every_started_status(word: Word, turns: u32, accept: Accept, now: Ms, expected: Status) {
        for status in started_statuses() {
            for task in [true, false] {
                let it = item(1, status, accept, task);
                let got = status_for(&it, &Worker::Alive { word, turns }, &limits(), now);
                let want = (status != expected).then_some(expected);
                assert_eq!(got, want, "{} from {} turns {turns} task {task}", word.word(), status.word());
            }
        }
    }

    fn seen(id: u32, worker: Worker) -> Seen {
        Seen { id: ItemId(id), worker }
    }

    fn state_of(items: Vec<Item>) -> State {
        State { items, ..State::default() }
    }

    #[test]
    fn the_running_word_makes_every_started_status_running_whatever_the_turns() {
        for turns in [0, 1, 7] {
            expect_for_every_started_status(Word::Running, turns, Accept::Auto, early(), Status::Running);
        }
    }

    #[test]
    fn the_background_word_makes_every_started_status_background() {
        for turns in [0, 1, 7] {
            expect_for_every_started_status(Word::Background, turns, Accept::Review, early(), Status::Background);
        }
    }

    #[test]
    fn the_asks_word_makes_every_started_status_wait_for_an_answer() {
        for turns in [0, 1, 7] {
            expect_for_every_started_status(Word::Asks, turns, Accept::Auto, early(), Status::Waiting(Wait::Asks));
        }
    }

    #[test]
    fn the_held_word_makes_every_started_status_wait_as_held() {
        for turns in [0, 1, 7] {
            expect_for_every_started_status(Word::Held, turns, Accept::Auto, early(), Status::Waiting(Wait::Held));
        }
    }

    #[test]
    fn the_blocked_word_makes_every_started_status_wait_as_blocked() {
        for turns in [0, 1, 7] {
            let blocked = Status::Waiting(Wait::Blocked);
            expect_for_every_started_status(Word::Blocked, turns, Accept::Auto, early(), blocked);
        }
    }

    #[test]
    fn the_needs_review_word_waits_for_review_even_with_accept_auto() {
        for accept in [Accept::Auto, Accept::Review] {
            for turns in [0, 1, 7] {
                let review = Status::Waiting(Wait::NeedsReview);
                expect_for_every_started_status(Word::NeedsReview, turns, accept, early(), review);
            }
        }
    }

    #[test]
    fn the_verified_word_is_done_with_accept_auto() {
        for turns in [0, 1, 7] {
            expect_for_every_started_status(Word::Verified, turns, Accept::Auto, early(), Status::Done);
        }
    }

    #[test]
    fn the_verified_word_waits_for_review_with_accept_review() {
        for turns in [0, 1, 7] {
            let review = Status::Waiting(Wait::NeedsReview);
            expect_for_every_started_status(Word::Verified, turns, Accept::Review, early(), review);
        }
    }

    #[test]
    fn no_report_after_a_turn_waits_as_no_report_from_every_started_status() {
        for turns in [1, 7, u32::MAX] {
            let no_report = Status::Waiting(Wait::NoReport);
            expect_for_every_started_status(Word::NoReport, turns, Accept::Auto, early(), no_report);
        }
    }

    #[test]
    fn no_report_without_a_turn_is_no_turn_yet_at_once_for_a_status_that_is_not_starting() {
        let no_turn_yet = Status::Waiting(Wait::NoTurnYet);
        for status in started_statuses().into_iter().filter(|s| *s != Status::Starting) {
            let got =
                status_for(&started(status), &Worker::Alive { word: Word::NoReport, turns: 0 }, &limits(), early());
            assert_eq!(got, (status != no_turn_yet).then_some(no_turn_yet), "{}", status.word());
        }
    }

    #[test]
    fn a_starting_item_without_a_turn_stays_starting_until_the_grace_ends_exactly() {
        let worker = Worker::Alive { word: Word::NoReport, turns: 0 };
        let grace = limits().start_grace_ms;
        for task in [true, false] {
            let it = item(1, Status::Starting, Accept::Auto, task);
            assert_eq!(status_for(&it, &worker, &limits(), SINCE), None);
            assert_eq!(status_for(&it, &worker, &limits(), SINCE + grace - 1), None);
            assert_eq!(status_for(&it, &worker, &limits(), SINCE + grace), Some(Status::Waiting(Wait::NoTurnYet)));
            assert_eq!(status_for(&it, &worker, &limits(), SINCE + grace + 1), Some(Status::Waiting(Wait::NoTurnYet)));
        }
    }

    #[test]
    fn the_grace_boundary_follows_the_configured_grace() {
        let worker = Worker::Alive { word: Word::NoReport, turns: 0 };
        let it = started(Status::Starting);
        let short = Limits { start_grace_ms: 10, ..Limits::default() };
        assert_eq!(status_for(&it, &worker, &short, SINCE + 9), None);
        assert_eq!(status_for(&it, &worker, &short, SINCE + 10), Some(Status::Waiting(Wait::NoTurnYet)));
        let none = Limits { start_grace_ms: 0, ..Limits::default() };
        assert_eq!(status_for(&it, &worker, &none, SINCE), Some(Status::Waiting(Wait::NoTurnYet)));
    }

    #[test]
    fn a_grace_end_beyond_the_largest_time_does_not_overflow() {
        let worker = Worker::Alive { word: Word::NoReport, turns: 0 };
        let mut it = started(Status::Starting);
        it.since_ms = Ms::MAX - 5;
        assert_eq!(status_for(&it, &worker, &limits(), Ms::MAX - 1), None);
        assert_eq!(status_for(&it, &worker, &limits(), Ms::MAX), Some(Status::Waiting(Wait::NoTurnYet)));
    }

    #[test]
    fn a_starting_item_with_a_turn_and_no_report_waits_as_no_report_before_the_grace_ends() {
        let got =
            status_for(&started(Status::Starting), &Worker::Alive { word: Word::NoReport, turns: 1 }, &limits(), SINCE);
        assert_eq!(got, Some(Status::Waiting(Wait::NoReport)));
    }

    #[test]
    fn a_gone_worker_makes_every_live_status_lost_once_its_task_is_recorded() {
        for status in live_statuses() {
            let got = status_for(&started(status), &Worker::Gone, &limits(), late());
            assert_eq!(got, Some(Status::Stopped(Stop::Lost)), "{}", status.word());
        }
    }

    #[test]
    fn a_gone_worker_leaves_a_starting_item_without_a_task_record_starting() {
        let it = item(1, Status::Starting, Accept::Auto, false);
        assert_eq!(status_for(&it, &Worker::Gone, &limits(), late()), None);
    }

    #[test]
    fn a_gone_worker_of_a_live_item_without_a_task_record_is_still_lost_when_not_starting() {
        for status in live_statuses().into_iter().filter(|s| *s != Status::Starting) {
            let it = item(1, status, Accept::Auto, false);
            assert_eq!(status_for(&it, &Worker::Gone, &limits(), late()), Some(Status::Stopped(Stop::Lost)));
        }
    }

    #[test]
    fn no_record_leaves_a_starting_item_without_a_task_starting() {
        let it = item(1, Status::Starting, Accept::Auto, false);
        for now in [0, early(), late(), Ms::MAX] {
            assert_eq!(status_for(&it, &Worker::NoRecord, &limits(), now), None);
        }
    }

    #[test]
    fn no_record_makes_a_starting_item_whose_task_was_recorded_lost() {
        let it = item(1, Status::Starting, Accept::Auto, true);
        for now in [0, early(), late()] {
            assert_eq!(status_for(&it, &Worker::NoRecord, &limits(), now), Some(Status::Stopped(Stop::Lost)));
        }
    }

    #[test]
    fn no_record_makes_every_started_live_item_lost() {
        for status in live_statuses().into_iter().filter(|s| *s != Status::Starting) {
            for task in [true, false] {
                let it = item(1, status, Accept::Auto, task);
                let got = status_for(&it, &Worker::NoRecord, &limits(), late());
                assert_eq!(got, Some(Status::Stopped(Stop::Lost)), "{}", status.word());
            }
        }
    }

    #[test]
    fn a_stopped_item_stays_as_it_is_while_no_worker_is_alive() {
        for stop in [Stop::StartRefused, Stop::Lost] {
            for worker in [Worker::Gone, Worker::NoRecord] {
                for task in [true, false] {
                    let it = item(1, Status::Stopped(stop), Accept::Auto, task);
                    assert_eq!(status_for(&it, &worker, &limits(), late()), None);
                }
            }
        }
    }

    #[test]
    fn a_lost_item_whose_worker_is_alive_again_maps_by_the_normal_rules() {
        let it = started(Status::Stopped(Stop::Lost));
        let running = Worker::Alive { word: Word::Running, turns: 3 };
        assert_eq!(status_for(&it, &running, &limits(), late()), Some(Status::Running));
        let asks = Worker::Alive { word: Word::Asks, turns: 3 };
        assert_eq!(status_for(&it, &asks, &limits(), late()), Some(Status::Waiting(Wait::Asks)));
    }

    #[test]
    fn final_pending_and_ready_items_never_change() {
        for status in [Status::Pending, Status::Ready, Status::Done, Status::Cancelled, Status::Skipped] {
            for accept in [Accept::Auto, Accept::Review] {
                for task in [true, false] {
                    let it = item(1, status, accept, task);
                    for worker in all_workers() {
                        for now in [0, SINCE, early(), late(), Ms::MAX] {
                            assert_eq!(status_for(&it, &worker, &limits(), now), None, "{}", status.word());
                        }
                        let state = state_of(vec![it.clone()]);
                        let seen = [seen(1, worker.clone())];
                        assert!(observe(&state, &seen, &limits(), late()).is_empty());
                        assert!(recover(&state, &seen, &limits(), late()).is_empty());
                    }
                }
            }
        }
    }

    #[test]
    fn an_unchanged_status_is_no_change() {
        let it = started(Status::Running);
        let worker = Worker::Alive { word: Word::Running, turns: 4 };
        assert_eq!(status_for(&it, &worker, &limits(), late()), None);
    }

    #[test]
    fn observe_emits_one_observed_op_per_changed_item_in_id_order() {
        let state = state_of(vec![
            item(3, Status::Running, Accept::Auto, true),
            item(1, Status::Starting, Accept::Auto, true),
            item(4, Status::Running, Accept::Auto, true),
            item(2, Status::Background, Accept::Review, true),
            item(5, Status::Waiting(Wait::Asks), Accept::Auto, true),
        ]);
        let seen = [
            seen(4, Worker::Alive { word: Word::Running, turns: 2 }),
            seen(2, Worker::Alive { word: Word::Verified, turns: 2 }),
            seen(3, Worker::Gone),
            seen(1, Worker::Alive { word: Word::Running, turns: 0 }),
            seen(9, Worker::Gone),
        ];
        let now = late();
        assert_eq!(
            observe(&state, &seen, &limits(), now),
            vec![
                Op::Observed { id: ItemId(1), status: Status::Running, at_ms: now },
                Op::Observed { id: ItemId(2), status: Status::Waiting(Wait::NeedsReview), at_ms: now },
                Op::Observed { id: ItemId(3), status: Status::Stopped(Stop::Lost), at_ms: now },
            ]
        );
    }

    #[test]
    fn observe_leaves_items_that_are_not_seen_untouched() {
        let state = state_of(vec![started(Status::Running)]);
        assert!(observe(&state, &[], &limits(), late()).is_empty());
        assert!(recover(&state, &[], &limits(), late()).is_empty());
    }

    #[test]
    fn observe_agrees_with_status_for_on_every_status_and_worker() {
        for status in Status::ALL {
            for task in [true, false] {
                let it = item(1, status, Accept::Auto, task);
                for worker in all_workers() {
                    for now in [early(), late()] {
                        let want: Vec<Op> = status_for(&it, &worker, &limits(), now)
                            .map(|s| Op::Observed { id: ItemId(1), status: s, at_ms: now })
                            .into_iter()
                            .collect();
                        let state = state_of(vec![it.clone()]);
                        assert_eq!(observe(&state, &[seen(1, worker.clone())], &limits(), now), want);
                    }
                }
            }
        }
    }

    #[test]
    fn recover_turns_a_starting_item_without_a_record_back_into_ready() {
        let state = state_of(vec![item(1, Status::Starting, Accept::Auto, false)]);
        assert_eq!(
            recover(&state, &[seen(1, Worker::NoRecord)], &limits(), late()),
            vec![Op::Observed { id: ItemId(1), status: Status::Ready, at_ms: late() }]
        );
    }

    #[test]
    fn recover_makes_a_starting_item_whose_recorded_task_has_no_record_lost() {
        let state = state_of(vec![item(1, Status::Starting, Accept::Auto, true)]);
        assert_eq!(
            recover(&state, &[seen(1, Worker::NoRecord)], &limits(), late()),
            vec![Op::Observed { id: ItemId(1), status: Status::Stopped(Stop::Lost), at_ms: late() }]
        );
    }

    #[test]
    fn recover_makes_a_starting_item_whose_worker_is_gone_lost_with_or_without_a_task() {
        for task in [true, false] {
            let state = state_of(vec![item(1, Status::Starting, Accept::Auto, task)]);
            assert_eq!(
                recover(&state, &[seen(1, Worker::Gone)], &limits(), late()),
                vec![Op::Observed { id: ItemId(1), status: Status::Stopped(Stop::Lost), at_ms: late() }]
            );
        }
    }

    #[test]
    fn recover_maps_a_starting_item_with_a_live_worker_by_the_normal_rules() {
        let state = state_of(vec![started(Status::Starting)]);
        let worker = Worker::Alive { word: Word::Asks, turns: 0 };
        assert_eq!(
            recover(&state, &[seen(1, worker)], &limits(), late()),
            vec![Op::Observed { id: ItemId(1), status: Status::Waiting(Wait::Asks), at_ms: late() }]
        );
    }

    #[test]
    fn recover_leaves_a_starting_item_without_a_turn_to_the_next_observe() {
        let state = state_of(vec![started(Status::Starting)]);
        let worker = Worker::Alive { word: Word::NoReport, turns: 0 };
        assert!(recover(&state, &[seen(1, worker)], &limits(), Ms::MAX).is_empty());
    }

    #[test]
    fn recover_makes_every_other_started_item_without_a_worker_lost() {
        for status in live_statuses().into_iter().filter(|s| *s != Status::Starting) {
            for worker in [Worker::NoRecord, Worker::Gone] {
                let state = state_of(vec![started(status)]);
                assert_eq!(
                    recover(&state, &[seen(1, worker)], &limits(), late()),
                    vec![Op::Observed { id: ItemId(1), status: Status::Stopped(Stop::Lost), at_ms: late() }],
                    "{}",
                    status.word()
                );
            }
        }
    }

    #[test]
    fn recover_maps_a_worker_that_is_alive_again_by_the_normal_rules() {
        for status in started_statuses().into_iter().filter(|s| *s != Status::Starting) {
            for task in [true, false] {
                let it = item(1, status, Accept::Review, task);
                for word in Word::ALL {
                    for turns in [0, 1, 7] {
                        let worker = Worker::Alive { word, turns };
                        let want: Vec<Op> = status_for(&it, &worker, &limits(), late())
                            .map(|s| Op::Observed { id: ItemId(1), status: s, at_ms: late() })
                            .into_iter()
                            .collect();
                        let state = state_of(vec![it.clone()]);
                        assert_eq!(recover(&state, &[seen(1, worker)], &limits(), late()), want);
                    }
                }
            }
        }
    }

    #[test]
    fn recover_emits_its_ops_in_id_order() {
        let state = state_of(vec![
            item(2, Status::Running, Accept::Auto, true),
            item(1, Status::Starting, Accept::Auto, false),
            item(3, Status::Starting, Accept::Auto, true),
        ]);
        let seen = [seen(3, Worker::NoRecord), seen(2, Worker::NoRecord), seen(1, Worker::NoRecord)];
        assert_eq!(
            recover(&state, &seen, &limits(), late()),
            vec![
                Op::Observed { id: ItemId(1), status: Status::Ready, at_ms: late() },
                Op::Observed { id: ItemId(2), status: Status::Stopped(Stop::Lost), at_ms: late() },
                Op::Observed { id: ItemId(3), status: Status::Stopped(Stop::Lost), at_ms: late() },
            ]
        );
    }

    #[test]
    fn neither_observe_nor_recover_ever_emits_anything_but_observed_ops_to_allowed_statuses() {
        for status in Status::ALL {
            for accept in [Accept::Auto, Accept::Review] {
                for task in [true, false] {
                    let state = state_of(vec![item(1, status, accept, task)]);
                    for worker in all_workers() {
                        let seen = [seen(1, worker.clone())];
                        for now in [early(), late()] {
                            for op in observe(&state, &seen, &limits(), now) {
                                let Op::Observed { status: to, .. } = op else { panic!("{op:?}") };
                                assert!(!matches!(
                                    to,
                                    Status::Pending
                                        | Status::Ready
                                        | Status::Starting
                                        | Status::Cancelled
                                        | Status::Skipped
                                        | Status::Stopped(Stop::GaveUp)
                                ));
                                if to == Status::Done {
                                    assert_eq!(accept, Accept::Auto);
                                    assert!(matches!(worker, Worker::Alive { word: Word::Verified, .. }));
                                }
                            }
                            for op in recover(&state, &seen, &limits(), now) {
                                let Op::Observed { status: to, .. } = op else { panic!("{op:?}") };
                                assert!(!matches!(
                                    to,
                                    Status::Pending | Status::Starting | Status::Cancelled | Status::Skipped
                                ));
                                if to == Status::Ready {
                                    assert_eq!(status, Status::Starting);
                                    assert_eq!(worker, Worker::NoRecord);
                                    assert!(!task);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_lost_item_is_never_turned_into_a_start_by_observe_or_recover() {
        for task in [true, false] {
            for accept in [Accept::Auto, Accept::Review] {
                let state = state_of(vec![item(1, Status::Stopped(Stop::Lost), accept, task)]);
                for worker in all_workers() {
                    let seen = [seen(1, worker.clone())];
                    for now in [0, early(), late(), Ms::MAX] {
                        let ops =
                            [observe(&state, &seen, &limits(), now), recover(&state, &seen, &limits(), now)].concat();
                        for op in ops {
                            assert!(!matches!(op, Op::Starting { .. } | Op::Requeue { .. }), "{op:?}");
                            let Op::Observed { status: to, .. } = op else { panic!("{op:?}") };
                            assert!(!matches!(to, Status::Pending | Status::Ready | Status::Starting), "{to:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn repeated_observation_after_applying_the_change_is_stable() {
        for status in started_statuses() {
            for task in [true, false] {
                for worker in all_workers() {
                    let mut it = item(1, status, Accept::Auto, task);
                    let now = late();
                    if let Some(next) = status_for(&it, &worker, &limits(), now) {
                        it.status = next;
                        it.since_ms = now;
                        if next.is_final() {
                            continue;
                        }
                        let again = status_for(&it, &worker, &limits(), now + limits().start_grace_ms);
                        assert_eq!(again, None, "{} then {} with {worker:?}", status.word(), next.word());
                    }
                }
            }
        }
    }

    #[test]
    fn recover_gives_up_a_start_that_never_happened_at_the_attempt_limit() {
        for (attempts, want) in
            [(2, Status::Ready), (3, Status::Stopped(Stop::GaveUp)), (4, Status::Stopped(Stop::GaveUp))]
        {
            let mut it = item(1, Status::Starting, Accept::Auto, false);
            it.attempts = attempts;
            let state = state_of(vec![it]);
            assert_eq!(
                recover(&state, &[seen(1, Worker::NoRecord)], &limits(), late()),
                vec![Op::Observed { id: ItemId(1), status: want, at_ms: late() }],
                "{attempts}"
            );
        }
        let mut it = item(1, Status::Starting, Accept::Auto, false);
        it.attempts = 3;
        let raised = Limits { max_attempts: 4, ..limits() };
        assert_eq!(
            recover(&state_of(vec![it]), &[seen(1, Worker::NoRecord)], &raised, late()),
            vec![Op::Observed { id: ItemId(1), status: Status::Ready, at_ms: late() }]
        );
    }

    #[test]
    fn a_skipped_item_with_a_live_worker_is_never_observed_again() {
        let it = item(1, Status::Skipped, Accept::Auto, true);
        for worker in all_workers() {
            assert_eq!(status_for(&it, &worker, &limits(), late()), None);
        }
        let state = state_of(vec![it]);
        assert!(observe(&state, &[seen(1, Worker::Gone)], &limits(), late()).is_empty());
        assert!(recover(&state, &[seen(1, Worker::NoRecord)], &limits(), late()).is_empty());
    }
}
