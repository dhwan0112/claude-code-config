use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::model::{
    Accept, Actor, Base, Brake, Grade, Host, Item, ItemId, Lease, Ms, Op, Spec, StartMode, State, Status, Stop, Wait,
    HOUR_MS,
};

pub fn check(actor: &Actor, state: &State, op: &Op) -> Result<(), String> {
    authorize(actor, state, op)?;
    validate(state, op)
}

pub fn apply(state: &mut State, op: &Op) -> Result<(), String> {
    validate(state, op)?;
    effect(state, op)?;
    state.seq = state.seq.saturating_add(1);
    Ok(())
}

pub fn replay(state: &mut State, ops: &[Op]) -> Vec<String> {
    ops.iter().filter_map(|op| apply(state, op).err().map(|e| skipped(op, &e))).collect()
}

fn skipped(op: &Op, error: &str) -> String {
    match (op.item(), op) {
        (Some(id), _) => format!("skipped {} {id}: {error}", op.kind()),
        (None, Op::Give { lease, .. }) => format!("skipped give lease {lease}: {error}"),
        (None, _) => format!("skipped {}: {error}", op.kind()),
    }
}

fn authorize(actor: &Actor, state: &State, op: &Op) -> Result<(), String> {
    let (grade, name) = match actor {
        Actor::Runner => return runner_may(op),
        Actor::Client { grade, name } => (*grade, name.as_str()),
    };
    if is_runner_only(op) {
        return Err(format!("{} is sent by the runner only", op.kind()));
    }
    if grade == Grade::Observe {
        return Err(format!("grade observe may not {}", op.kind()));
    }
    match op {
        Op::Add { spec, by, grade: carried, .. } => {
            if by != name || *carried != grade {
                return Err(format!("an add by {name} must carry by {name} and grade {}", grade.word()));
            }
            if grade == Grade::Propose && (spec.start != StartMode::Held || spec.accept != Accept::Review) {
                return Err("grade propose may add only items with start held and accept review".to_string());
            }
            Ok(())
        }
        Op::Edit { id, spec, .. } => {
            at_least(grade, Grade::Plan, op)?;
            owned(grade, name, state, *id)?;
            match state.item(*id) {
                Some(item)
                    if grade < Grade::Person && item.spec.accept == Accept::Review && spec.accept != Accept::Review =>
                {
                    Err(format!("{id} waits for the person's review; only the person may drop it"))
                }
                _ => Ok(()),
            }
        }
        Op::Requeue { id, .. } => {
            at_least(grade, Grade::Plan, op)?;
            owned(grade, name, state, *id)
        }
        Op::Cancel { id, .. } => {
            owned(grade, name, state, *id)?;
            match state.item(*id) {
                Some(item) if grade == Grade::Propose && !matches!(item.status, Status::Pending | Status::Ready) => {
                    Err(format!(
                        "grade propose may cancel only items that have not started; {id} is {}",
                        item.status.word()
                    ))
                }
                _ => Ok(()),
            }
        }
        Op::Accept { id, .. } => {
            at_least(grade, Grade::Plan, op)?;
            owned(grade, name, state, *id)?;
            match state.item(*id) {
                Some(item) if grade < Grade::Person && item.spec.accept == Accept::Review => {
                    Err(format!("{id} waits for the person's review"))
                }
                _ => Ok(()),
            }
        }
        Op::Pause { grade: carried, by, .. } => {
            if by != name || *carried != grade {
                Err(format!("a pause by {name} must carry by {name} and grade {}", grade.word()))
            } else {
                Ok(())
            }
        }
        Op::Resume { grade: carried, .. } => {
            at_least(grade, Grade::Plan, op)?;
            if *carried != grade {
                Err(format!("a resume by {name} must carry grade {}", grade.word()))
            } else {
                Ok(())
            }
        }
        Op::Take { .. } | Op::Give { .. } => at_least(grade, Grade::Plan, op),
        Op::Starting { .. } | Op::Started { .. } | Op::StartRefused { .. } | Op::Observed { .. } => {
            Err(format!("{} is sent by the runner only", op.kind()))
        }
    }
}

fn is_runner_only(op: &Op) -> bool {
    matches!(op, Op::Starting { .. } | Op::Started { .. } | Op::StartRefused { .. } | Op::Observed { .. })
}

fn runner_may(op: &Op) -> Result<(), String> {
    match op {
        Op::Starting { .. }
        | Op::Started { .. }
        | Op::StartRefused { .. }
        | Op::Observed { .. }
        | Op::Take { .. }
        | Op::Give { .. } => Ok(()),
        _ => Err(format!("the runner may not {}", op.kind())),
    }
}

fn at_least(grade: Grade, least: Grade, op: &Op) -> Result<(), String> {
    if grade < least {
        Err(format!("grade {} may not {}", grade.word(), op.kind()))
    } else {
        Ok(())
    }
}

fn owned(grade: Grade, name: &str, state: &State, id: ItemId) -> Result<(), String> {
    if grade == Grade::Person {
        return Ok(());
    }
    match state.item(id) {
        Some(item) if item.by != name => Err(format!("{id} was added by {}, not by {name}", item.by)),
        Some(item) if item.by_grade > grade => {
            Err(format!("{id} was added with grade {}; grade {} may not change it", item.by_grade.word(), grade.word()))
        }
        _ => Ok(()),
    }
}

fn find(state: &State, id: ItemId) -> Result<&Item, String> {
    state.item(id).ok_or_else(|| format!("{id}: no such item"))
}

fn find_mut(state: &mut State, id: ItemId) -> Result<&mut Item, String> {
    state.item_mut(id).ok_or_else(|| format!("{id}: no such item"))
}

pub const NAME_MAX: usize = 64;

pub fn check_name(what: &str, name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err(format!("the {what} name must not be empty"));
    }
    if name.len() > NAME_MAX || !name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) {
        return Err(format!(
            "the {what} name {name:?} must be 1 to {NAME_MAX} letters, digits, dots, dashes or underscores"
        ));
    }
    Ok(())
}

fn check_base(base: &Base) -> Result<(), String> {
    match base {
        Base::Branch(branch) if branch.is_empty() => Err("the base branch must not be empty".to_string()),
        Base::Branch(branch) if branch.starts_with('@') => {
            Err(format!("the base branch {branch:?} must not start with @ (an item's branch is written @qN)"))
        }
        Base::Branch(_) | Base::After(_) => Ok(()),
    }
}

fn check_host(host: &Host) -> Result<(), String> {
    match host {
        Host::Local => Ok(()),
        Host::Named(name) if name == Host::Local.text() => {
            Err(format!("the host name {name:?} is kept for the local host"))
        }
        Host::Named(name) => check_name("host", name),
    }
}

fn cancelled_while_starting(item: &Item) -> bool {
    item.status == Status::Cancelled && item.token.is_some() && item.task.is_none()
}

pub(crate) fn validate(state: &State, op: &Op) -> Result<(), String> {
    match op {
        Op::Add { id, spec, .. } => {
            let expected = state.next_id.checked_add(1).ok_or("no item id is left")?;
            if id.0 != expected {
                return Err(format!("the new item must be q{expected}, not {id}"));
            }
            check_spec(state, *id, spec)
        }
        Op::Edit { id, spec, .. } => {
            let item = find(state, *id)?;
            if !matches!(item.status, Status::Pending | Status::Ready) {
                return Err(format!("{id} is {}: only a pending or ready item can be edited", item.status.word()));
            }
            check_spec(state, *id, spec)
        }
        Op::Cancel { id, .. } => {
            let item = find(state, *id)?;
            if item.status.is_final() {
                return Err(format!("{id} is already {}", item.status.word()));
            }
            Ok(())
        }
        Op::Accept { id, .. } => {
            let item = find(state, *id)?;
            if !matches!(
                item.status,
                Status::Waiting(Wait::Blocked | Wait::NeedsReview | Wait::NoReport) | Status::Stopped(_)
            ) {
                return Err(format!(
                    "{id} is {}: only a blocked, needs_review, no_report or stopped item can be accepted",
                    item.status.word()
                ));
            }
            Ok(())
        }
        Op::Requeue { id, .. } => {
            let item = find(state, *id)?;
            if !matches!(item.status, Status::Stopped(_)) {
                return Err(format!("{id} is {}: only a stopped item can be requeued", item.status.word()));
            }
            Ok(())
        }
        Op::Pause { grade, .. } => match &state.brake {
            Some(brake) if brake.grade > *grade => {
                Err(format!("already paused by {} with grade {}", brake.by, brake.grade.word()))
            }
            _ => Ok(()),
        },
        Op::Resume { grade, .. } => match &state.brake {
            None => Err("the queue is not paused".to_string()),
            Some(brake) if brake.grade > *grade => Err(format!(
                "the brake was set with grade {}; grade {} may not lift it",
                brake.grade.word(),
                grade.word()
            )),
            Some(_) => Ok(()),
        },
        Op::Starting { id, token, host, .. } => {
            let item = find(state, *id)?;
            if item.status != Status::Ready {
                return Err(format!("{id} is {}: only a ready item can start", item.status.word()));
            }
            if let Some(brake) = &state.brake {
                return Err(format!("paused by {}: no new start", brake.by));
            }
            let expected = state.next_token.checked_add(1).ok_or("no start token is left")?;
            if *token != expected {
                return Err(format!("the start token must be {expected}, not {token}"));
            }
            check_name("host", host)
        }
        Op::Started { id, token, .. } | Op::StartRefused { id, token, .. } => {
            let item = find(state, *id)?;
            if item.status != Status::Starting && !cancelled_while_starting(item) {
                return Err(format!("{id} is {}, not starting", item.status.word()));
            }
            if item.token != Some(*token) {
                return Err(format!("{id} started with another token than {token}"));
            }
            match op {
                Op::Started { .. } if item.task.is_some() => Err(format!("{id} already has its task recorded")),
                Op::Started { task, .. } => check_name("task", task),
                _ => Ok(()),
            }
        }
        Op::Observed { id, status, .. } => observable(find(state, *id)?, *status),
        Op::Take { lease, resource, units, item, .. } => {
            let expected = state.next_lease.checked_add(1).ok_or("no lease id is left")?;
            if *lease != expected {
                return Err(format!("the new lease must be {expected}, not {lease}"));
            }
            check_name("resource", resource)?;
            if *units == 0 {
                return Err(format!("{resource}: a lease of 0 units"));
            }
            if let Some(id) = item {
                find(state, *id)?;
            }
            Ok(())
        }
        Op::Give { lease, .. } => {
            if state.leases.iter().any(|l| l.id == *lease) {
                Ok(())
            } else {
                Err(format!("lease {lease}: no such lease"))
            }
        }
    }
}

fn observable(item: &Item, to: Status) -> Result<(), String> {
    let from = item.status;
    if from.is_final() {
        return Err(format!("{} is {}: a final item is not observed", item.id, from.word()));
    }
    if matches!(from, Status::Pending | Status::Ready) {
        return Err(format!("{} is {}: it has no worker to observe", item.id, from.word()));
    }
    let allowed = match to {
        Status::Ready => from == Status::Starting,
        Status::Pending | Status::Starting | Status::Cancelled => false,
        Status::Running | Status::Background | Status::Waiting(_) | Status::Stopped(_) | Status::Done => true,
    };
    if allowed {
        Ok(())
    } else {
        Err(format!("{} is {}: it cannot be observed as {}", item.id, from.word(), to.word()))
    }
}

fn check_spec(state: &State, id: ItemId, spec: &Spec) -> Result<(), String> {
    if spec.title.trim().is_empty() {
        return Err("the title must not be empty".to_string());
    }
    let mut listed = BTreeSet::new();
    for dep in &spec.after {
        if *dep == id {
            return Err(format!("{id} cannot come after itself"));
        }
        if !listed.insert(*dep) {
            return Err(format!("{dep} is listed twice in after"));
        }
        if state.item(*dep).is_none() {
            return Err(format!("after {dep}: no such item"));
        }
    }
    check_base(&spec.base)?;
    check_host(&spec.host)?;
    if let Base::After(base) = &spec.base {
        if !spec.after.contains(base) {
            return Err(format!("base @{base} needs {base} in after"));
        }
    }
    for need in &spec.needs {
        check_name("resource", &need.resource)?;
        if need.units == 0 {
            return Err(format!("{}: a need of 0 units", need.resource));
        }
    }
    match cycle(state, id, &spec.after) {
        Some(path) => {
            let words: Vec<String> = path.iter().map(ItemId::to_string).collect();
            Err(format!("after creates a cycle: {}", words.join(" -> ")))
        }
        None => Ok(()),
    }
}

fn deps_of<'a>(state: &'a State, id: ItemId, after: &'a [ItemId], of: ItemId) -> &'a [ItemId] {
    if of == id {
        after
    } else {
        state.item(of).map(|i| i.spec.after.as_slice()).unwrap_or(&[])
    }
}

fn visit(parent: &mut BTreeMap<ItemId, ItemId>, queue: &mut VecDeque<ItemId>, dep: ItemId, from: ItemId) {
    if let Entry::Vacant(slot) = parent.entry(dep) {
        slot.insert(from);
        queue.push_back(dep);
    }
}

fn cycle(state: &State, id: ItemId, after: &[ItemId]) -> Option<Vec<ItemId>> {
    let mut parent: BTreeMap<ItemId, ItemId> = BTreeMap::new();
    let mut queue = VecDeque::new();
    for &dep in after {
        if dep != id {
            visit(&mut parent, &mut queue, dep, id);
        }
    }
    while let Some(node) = queue.pop_front() {
        for &dep in deps_of(state, id, after, node) {
            if dep == id {
                let mut back = vec![node];
                let mut cur = node;
                while let Some(&up) = parent.get(&cur) {
                    if up == id {
                        break;
                    }
                    back.push(up);
                    cur = up;
                }
                let mut path = vec![id];
                path.extend(back.into_iter().rev());
                path.push(id);
                return Some(path);
            }
            visit(&mut parent, &mut queue, dep, node);
        }
    }
    None
}

fn all_done(state: &State, after: &[ItemId]) -> bool {
    after.iter().all(|d| state.item(*d).is_some_and(|i| i.status == Status::Done))
}

fn waiting_status(state: &State, after: &[ItemId]) -> Status {
    if all_done(state, after) {
        Status::Ready
    } else {
        Status::Pending
    }
}

fn set_status(item: &mut Item, status: Status, at_ms: Ms) {
    if item.status != status {
        item.status = status;
        item.since_ms = at_ms;
    }
}

fn clear_start(item: &mut Item) {
    item.token = None;
    item.task = None;
    item.branch = None;
    item.host_used = None;
}

fn release(state: &mut State, at_ms: Ms) {
    let ready: Vec<ItemId> =
        state.items.iter().filter(|i| i.status == Status::Pending && state.deps_done(i)).map(|i| i.id).collect();
    for id in ready {
        if let Some(item) = state.item_mut(id) {
            set_status(item, Status::Ready, at_ms);
        }
    }
}

fn effect(state: &mut State, op: &Op) -> Result<(), String> {
    match op {
        Op::Add { id, spec, by, grade, at_ms } => {
            let status = waiting_status(state, &spec.after);
            state.items.push(Item {
                id: *id,
                spec: spec.clone(),
                by: by.clone(),
                by_grade: *grade,
                status,
                added_ms: *at_ms,
                since_ms: *at_ms,
                attempts: 0,
                token: None,
                task: None,
                branch: None,
                host_used: None,
                why: String::new(),
            });
            state.next_id = id.0;
        }
        Op::Edit { id, spec, at_ms } => {
            let status = waiting_status(state, &spec.after);
            let item = find_mut(state, *id)?;
            item.spec = spec.clone();
            set_status(item, status, *at_ms);
        }
        Op::Cancel { id, at_ms } => {
            let item = find_mut(state, *id)?;
            if item.status.holds_open() {
                item.why = format!("cancelled while {}: the worker goes on; close it yourself", item.status.word());
            }
            set_status(item, Status::Cancelled, *at_ms);
        }
        Op::Accept { id, at_ms } => {
            set_status(find_mut(state, *id)?, Status::Done, *at_ms);
            release(state, *at_ms);
        }
        Op::Requeue { id, at_ms } => {
            let status = waiting_status(state, &find(state, *id)?.spec.after);
            let item = find_mut(state, *id)?;
            clear_start(item);
            item.why.clear();
            set_status(item, status, *at_ms);
        }
        Op::Pause { grade, by, reason, at_ms } => {
            state.brake = Some(Brake { grade: *grade, by: by.clone(), reason: reason.clone(), at_ms: *at_ms });
        }
        Op::Resume { .. } => state.brake = None,
        Op::Starting { id, token, host, at_ms } => {
            let item = find_mut(state, *id)?;
            set_status(item, Status::Starting, *at_ms);
            item.token = Some(*token);
            item.host_used = Some(host.clone());
            item.attempts = item.attempts.saturating_add(1);
            state.starts_ms.retain(|&t| t.saturating_add(HOUR_MS) > *at_ms);
            state.starts_ms.push(*at_ms);
            state.next_token = *token;
        }
        Op::Started { id, task, branch, .. } => {
            let item = find_mut(state, *id)?;
            item.task = Some(task.clone());
            item.branch = Some(branch.clone());
        }
        Op::StartRefused { id, why, at_ms, .. } => {
            let item = find_mut(state, *id)?;
            if item.status == Status::Cancelled {
                item.why = format!("cancelled while starting; the start was refused: {why}");
            } else {
                set_status(item, Status::Stopped(Stop::StartRefused), *at_ms);
                item.why = why.clone();
            }
        }
        Op::Observed { id, status, at_ms } => {
            if *status == Status::Ready {
                let status = waiting_status(state, &find(state, *id)?.spec.after);
                let item = find_mut(state, *id)?;
                clear_start(item);
                set_status(item, status, *at_ms);
            } else {
                set_status(find_mut(state, *id)?, *status, *at_ms);
                if *status == Status::Done {
                    release(state, *at_ms);
                }
            }
        }
        Op::Take { lease, resource, units, item, pid, at_ms } => {
            state.leases.push(Lease {
                id: *lease,
                resource: resource.clone(),
                units: *units,
                item: *item,
                pid: *pid,
                since_ms: *at_ms,
            });
            state.next_lease = *lease;
        }
        Op::Give { lease, .. } => state.leases.retain(|l| l.id != *lease),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Need;

    fn q(n: u32) -> ItemId {
        ItemId(n)
    }

    fn client(grade: Grade, name: &str) -> Actor {
        Actor::Client { grade, name: name.to_string() }
    }

    fn spec(title: &str, after: &[u32]) -> Spec {
        let mut s = Spec::new(title);
        s.after = after.iter().map(|&n| q(n)).collect();
        s
    }

    fn proposal(title: &str) -> Spec {
        let mut s = Spec::new(title);
        s.start = StartMode::Held;
        s.accept = Accept::Review;
        s
    }

    fn add_op(state: &State, actor: &Actor, spec: Spec, at_ms: Ms) -> Op {
        Op::Add {
            id: ItemId(state.next_id + 1),
            spec,
            by: actor.name().to_string(),
            grade: actor.grade().unwrap_or(Grade::Person),
            at_ms,
        }
    }

    fn run(state: &mut State, actor: &Actor, op: &Op) -> Result<(), String> {
        check(actor, state, op)?;
        apply(state, op)
    }

    fn add_as(state: &mut State, actor: &Actor, spec: Spec) -> ItemId {
        let op = add_op(state, actor, spec, 1000);
        run(state, actor, &op).unwrap();
        ItemId(state.next_id)
    }

    fn add(state: &mut State, title: &str, after: &[u32]) -> ItemId {
        add_as(state, &Actor::person(), spec(title, after))
    }

    fn put(state: &mut State, id: ItemId, status: Status) {
        state.item_mut(id).unwrap().status = status;
    }

    fn status(state: &State, id: ItemId) -> Status {
        state.item(id).unwrap().status
    }

    fn starting_op(state: &State, id: ItemId, at_ms: Ms) -> Op {
        Op::Starting { id, token: state.next_token + 1, host: "local".to_string(), at_ms }
    }

    fn start(state: &mut State, id: ItemId, at_ms: Ms) -> u64 {
        let op = starting_op(state, id, at_ms);
        run(state, &Actor::Runner, &op).unwrap();
        state.next_token
    }

    fn started(state: &mut State, id: ItemId, at_ms: Ms) {
        let token = start(state, id, at_ms);
        let op = Op::Started { id, token, task: format!("t{}", id.0), branch: format!("b{}", id.0), at_ms };
        run(state, &Actor::Runner, &op).unwrap();
    }

    fn observe(state: &mut State, id: ItemId, to: Status, at_ms: Ms) -> Result<(), String> {
        run(state, &Actor::Runner, &Op::Observed { id, status: to, at_ms })
    }

    fn client_ops(state: &State, name: &str, grade: Grade) -> Vec<Op> {
        vec![
            Op::Add { id: ItemId(state.next_id + 1), spec: Spec::new("x"), by: name.to_string(), grade, at_ms: 5 },
            Op::Edit { id: q(1), spec: Spec::new("x"), at_ms: 5 },
            Op::Cancel { id: q(1), at_ms: 5 },
            Op::Accept { id: q(1), at_ms: 5 },
            Op::Requeue { id: q(1), at_ms: 5 },
            Op::Pause { grade, by: name.to_string(), reason: String::new(), at_ms: 5 },
            Op::Resume { grade, at_ms: 5 },
            Op::Take {
                lease: state.next_lease + 1,
                resource: "heavy".to_string(),
                units: 1,
                item: None,
                pid: 7,
                at_ms: 5,
            },
            Op::Give { lease: 1, at_ms: 5 },
        ]
    }

    fn runner_ops() -> Vec<Op> {
        vec![
            Op::Starting { id: q(1), token: 1, host: "local".to_string(), at_ms: 5 },
            Op::Started { id: q(1), token: 1, task: "t1".to_string(), branch: "b".to_string(), at_ms: 5 },
            Op::StartRefused { id: q(1), token: 1, why: "no".to_string(), at_ms: 5 },
            Op::Observed { id: q(1), status: Status::Running, at_ms: 5 },
        ]
    }

    #[test]
    fn an_observer_may_do_nothing() {
        let mut state = State::default();
        add(&mut state, "one", &[]);
        let observer = client(Grade::Observe, "eye");
        for op in client_ops(&state, "eye", Grade::Observe).iter().chain(runner_ops().iter()) {
            let err = check(&observer, &state, op).unwrap_err();
            assert!(!err.is_empty(), "{}", op.kind());
        }
        for op in client_ops(&state, "eye", Grade::Observe) {
            assert!(check(&observer, &state, &op).unwrap_err().contains("observe"), "{}", op.kind());
        }
    }

    #[test]
    fn clients_may_never_send_runner_ops() {
        let mut state = State::default();
        let id = add(&mut state, "one", &[]);
        for grade in [Grade::Propose, Grade::Plan, Grade::Person] {
            let actor = client(grade, "person");
            for op in runner_ops() {
                let err = check(&actor, &state, &op).unwrap_err();
                assert!(err.contains("runner only"), "{}: {err}", op.kind());
            }
        }
        assert!(check(&Actor::Runner, &state, &starting_op(&state, id, 5)).is_ok());
    }

    #[test]
    fn the_runner_records_starts_observations_and_leases_but_no_client_ops() {
        let mut state = State::default();
        add(&mut state, "one", &[]);
        let take = Op::Take { lease: 1, resource: "heavy".to_string(), units: 1, item: None, pid: 9, at_ms: 5 };
        assert!(check(&Actor::Runner, &state, &take).is_ok());
        apply(&mut state, &take).unwrap();
        assert!(check(&Actor::Runner, &state, &Op::Give { lease: 1, at_ms: 6 }).is_ok());
        for op in client_ops(&state, "runner", Grade::Person) {
            if matches!(op, Op::Take { .. } | Op::Give { .. }) {
                continue;
            }
            let err = check(&Actor::Runner, &state, &op).unwrap_err();
            assert!(err.contains("the runner may not"), "{}: {err}", op.kind());
        }
    }

    #[test]
    fn a_proposer_may_add_only_held_items_that_wait_for_review() {
        let mut state = State::default();
        let proposer = client(Grade::Propose, "bot");
        let mut run_spec = proposal("a");
        run_spec.start = StartMode::Run;
        let mut auto_spec = proposal("b");
        auto_spec.accept = Accept::Auto;
        for bad in [run_spec, auto_spec, Spec::new("c")] {
            let op = add_op(&state, &proposer, bad, 5);
            assert!(check(&proposer, &state, &op).unwrap_err().contains("held"));
        }
        let id = add_as(&mut state, &proposer, proposal("good"));
        let item = state.item(id).unwrap();
        assert_eq!((item.by.as_str(), item.by_grade), ("bot", Grade::Propose));
    }

    #[test]
    fn an_add_must_carry_the_senders_name_and_grade() {
        let state = State::default();
        let planner = client(Grade::Plan, "plan");
        let other_name =
            Op::Add { id: q(1), spec: Spec::new("a"), by: "person".to_string(), grade: Grade::Plan, at_ms: 5 };
        let higher = Op::Add { id: q(1), spec: Spec::new("a"), by: "plan".to_string(), grade: Grade::Person, at_ms: 5 };
        assert!(check(&planner, &state, &other_name).unwrap_err().contains("must carry"));
        assert!(check(&planner, &state, &higher).unwrap_err().contains("must carry"));
        let fine = Op::Add { id: q(1), spec: Spec::new("a"), by: "plan".to_string(), grade: Grade::Plan, at_ms: 5 };
        assert!(check(&planner, &state, &fine).is_ok());
    }

    #[test]
    fn a_proposer_may_cancel_only_its_own_items_that_have_not_started() {
        let mut state = State::default();
        let proposer = client(Grade::Propose, "bot");
        let mine = add_as(&mut state, &proposer, proposal("mine"));
        let theirs = add(&mut state, "theirs", &[]);
        let err = check(&proposer, &state, &Op::Cancel { id: theirs, at_ms: 5 }).unwrap_err();
        assert!(err.contains("added by person, not by bot"), "{err}");
        for st in Status::ALL {
            put(&mut state, mine, st);
            let result = check(&proposer, &state, &Op::Cancel { id: mine, at_ms: 5 });
            assert_eq!(result.is_ok(), matches!(st, Status::Pending | Status::Ready), "{}", st.word());
        }
        put(&mut state, mine, Status::Pending);
        run(&mut state, &proposer, &Op::Cancel { id: mine, at_ms: 5 }).unwrap();
        assert_eq!(status(&state, mine), Status::Cancelled);
    }

    #[test]
    fn a_proposer_may_not_edit_accept_requeue_take_or_give() {
        let mut state = State::default();
        let proposer = client(Grade::Propose, "bot");
        let id = add_as(&mut state, &proposer, proposal("mine"));
        put(&mut state, id, Status::Stopped(Stop::Lost));
        state.leases.push(Lease { id: 1, resource: "heavy".to_string(), units: 1, item: None, pid: 3, since_ms: 0 });
        state.next_lease = 1;
        let ops = [
            Op::Edit { id, spec: proposal("x"), at_ms: 5 },
            Op::Accept { id, at_ms: 5 },
            Op::Requeue { id, at_ms: 5 },
            Op::Take { lease: 2, resource: "heavy".to_string(), units: 1, item: None, pid: 3, at_ms: 5 },
            Op::Give { lease: 1, at_ms: 5 },
        ];
        for op in ops {
            let err = check(&proposer, &state, &op).unwrap_err();
            assert_eq!(err, format!("grade propose may not {}", op.kind()));
        }
    }

    #[test]
    fn a_planner_may_edit_cancel_and_requeue_only_its_own_items() {
        let mut state = State::default();
        let planner = client(Grade::Plan, "plan");
        let mine = add_as(&mut state, &planner, Spec::new("mine"));
        let theirs = add(&mut state, "theirs", &[]);
        for id in [mine, theirs] {
            let edit = Op::Edit { id, spec: Spec::new("new"), at_ms: 5 };
            assert_eq!(check(&planner, &state, &edit).is_ok(), id == mine);
            let cancel = Op::Cancel { id, at_ms: 5 };
            assert_eq!(check(&planner, &state, &cancel).is_ok(), id == mine);
            put(&mut state, id, Status::Stopped(Stop::Lost));
            let requeue = Op::Requeue { id, at_ms: 5 };
            assert_eq!(check(&planner, &state, &requeue).is_ok(), id == mine);
            put(&mut state, id, Status::Running);
            assert_eq!(check(&planner, &state, &Op::Cancel { id, at_ms: 5 }).is_ok(), id == mine);
        }
    }

    #[test]
    fn a_planner_may_accept_its_own_item_unless_it_waits_for_review() {
        let mut state = State::default();
        let planner = client(Grade::Plan, "plan");
        let auto = add_as(&mut state, &planner, Spec::new("auto"));
        let mut review_spec = Spec::new("review");
        review_spec.accept = Accept::Review;
        let review = add_as(&mut state, &planner, review_spec);
        let theirs = add(&mut state, "theirs", &[]);
        for id in [auto, review, theirs] {
            put(&mut state, id, Status::Waiting(Wait::Blocked));
        }
        assert!(check(&planner, &state, &Op::Accept { id: auto, at_ms: 5 }).is_ok());
        let err = check(&planner, &state, &Op::Accept { id: review, at_ms: 5 }).unwrap_err();
        assert_eq!(err, "q2 waits for the person's review");
        assert!(check(&planner, &state, &Op::Accept { id: theirs, at_ms: 5 }).is_err());
        assert!(check(&Actor::person(), &state, &Op::Accept { id: review, at_ms: 5 }).is_ok());
    }

    #[test]
    fn the_person_may_do_every_client_op_on_any_item() {
        let mut state = State::default();
        let bot = client(Grade::Plan, "bot");
        let id = add_as(&mut state, &bot, Spec::new("theirs"));
        let person = Actor::person();
        assert!(check(&person, &state, &Op::Edit { id, spec: Spec::new("x"), at_ms: 5 }).is_ok());
        assert!(check(&person, &state, &Op::Cancel { id, at_ms: 5 }).is_ok());
        put(&mut state, id, Status::Stopped(Stop::StartRefused));
        assert!(check(&person, &state, &Op::Requeue { id, at_ms: 5 }).is_ok());
        assert!(check(&person, &state, &Op::Accept { id, at_ms: 5 }).is_ok());
        let take = Op::Take { lease: 1, resource: "heavy".to_string(), units: 2, item: Some(id), pid: 1, at_ms: 5 };
        run(&mut state, &person, &take).unwrap();
        run(&mut state, &person, &Op::Give { lease: 1, at_ms: 6 }).unwrap();
        let pause = Op::Pause { grade: Grade::Person, by: "person".to_string(), reason: "r".to_string(), at_ms: 7 };
        run(&mut state, &person, &pause).unwrap();
        run(&mut state, &person, &Op::Resume { grade: Grade::Person, at_ms: 8 }).unwrap();
        assert!(state.brake.is_none());
    }

    #[test]
    fn pausing_and_resuming_follow_the_grade_of_the_brake() {
        let mut state = State::default();
        let proposer = client(Grade::Propose, "bot");
        let planner = client(Grade::Plan, "plan");
        let person = Actor::person();
        let pause =
            |grade: Grade, by: &str| Op::Pause { grade, by: by.to_string(), reason: "why".to_string(), at_ms: 3 };
        assert!(check(&planner, &state, &Op::Resume { grade: Grade::Plan, at_ms: 1 })
            .unwrap_err()
            .contains("not paused"));
        run(&mut state, &proposer, &pause(Grade::Propose, "bot")).unwrap();
        let brake = state.brake.clone().unwrap();
        assert_eq!(
            (brake.grade, brake.by.as_str(), brake.reason.as_str(), brake.at_ms),
            (Grade::Propose, "bot", "why", 3)
        );
        let err = check(&proposer, &state, &Op::Resume { grade: Grade::Propose, at_ms: 4 }).unwrap_err();
        assert_eq!(err, "grade propose may not resume");
        run(&mut state, &planner, &Op::Resume { grade: Grade::Plan, at_ms: 4 }).unwrap();
        assert!(state.brake.is_none());
        run(&mut state, &planner, &pause(Grade::Plan, "plan")).unwrap();
        let other_planner = client(Grade::Plan, "lead");
        assert!(check(&other_planner, &state, &Op::Resume { grade: Grade::Plan, at_ms: 5 }).is_ok());
        assert!(check(&proposer, &state, &pause(Grade::Propose, "bot")).unwrap_err().contains("already paused"));
        run(&mut state, &person, &pause(Grade::Person, "person")).unwrap();
        let err = check(&planner, &state, &Op::Resume { grade: Grade::Plan, at_ms: 6 }).unwrap_err();
        assert_eq!(err, "the brake was set with grade person; grade plan may not lift it");
        assert!(check(&planner, &state, &pause(Grade::Plan, "plan")).is_err());
        let forged = Op::Resume { grade: Grade::Person, at_ms: 6 };
        assert!(check(&planner, &state, &forged).unwrap_err().contains("must carry"));
        let forged_pause = Op::Pause { grade: Grade::Person, by: "plan".to_string(), reason: String::new(), at_ms: 6 };
        assert!(check(&planner, &state, &forged_pause).unwrap_err().contains("must carry"));
        run(&mut state, &person, &Op::Resume { grade: Grade::Person, at_ms: 7 }).unwrap();
        assert!(state.brake.is_none());
    }

    #[test]
    fn a_new_item_must_take_the_next_id() {
        let mut state = State::default();
        let person = Actor::person();
        let wrong =
            Op::Add { id: q(2), spec: Spec::new("a"), by: "person".to_string(), grade: Grade::Person, at_ms: 1 };
        assert_eq!(check(&person, &state, &wrong).unwrap_err(), "the new item must be q1, not q2");
        add(&mut state, "a", &[]);
        assert_eq!(state.next_id, 1);
        let again =
            Op::Add { id: q(1), spec: Spec::new("b"), by: "person".to_string(), grade: Grade::Person, at_ms: 1 };
        assert_eq!(apply(&mut state, &again).unwrap_err(), "the new item must be q2, not q1");
        assert_eq!(add(&mut state, "b", &[]), q(2));
    }

    #[test]
    fn an_empty_title_is_refused() {
        let state = State::default();
        let person = Actor::person();
        for title in ["", "   "] {
            let op = add_op(&state, &person, Spec::new(title), 1);
            assert_eq!(check(&person, &state, &op).unwrap_err(), "the title must not be empty");
        }
    }

    #[test]
    fn after_ids_must_exist_without_duplicates_or_self() {
        let mut state = State::default();
        let person = Actor::person();
        let one = add(&mut state, "one", &[]);
        let missing = add_op(&state, &person, spec("x", &[7]), 1);
        assert_eq!(check(&person, &state, &missing).unwrap_err(), "after q7: no such item");
        let twice = add_op(&state, &person, spec("x", &[1, 1]), 1);
        assert_eq!(check(&person, &state, &twice).unwrap_err(), "q1 is listed twice in after");
        let selfish = add_op(&state, &person, spec("x", &[2]), 1);
        assert_eq!(check(&person, &state, &selfish).unwrap_err(), "q2 cannot come after itself");
        let edit_self = Op::Edit { id: one, spec: spec("one", &[1]), at_ms: 1 };
        assert_eq!(check(&person, &state, &edit_self).unwrap_err(), "q1 cannot come after itself");
    }

    #[test]
    fn a_base_after_an_item_requires_that_item_in_after() {
        let mut state = State::default();
        let person = Actor::person();
        add(&mut state, "one", &[]);
        add(&mut state, "two", &[]);
        let mut s = spec("three", &[2]);
        s.base = Base::After(q(1));
        let op = add_op(&state, &person, s.clone(), 1);
        assert_eq!(check(&person, &state, &op).unwrap_err(), "base @q1 needs q1 in after");
        s.after.push(q(1));
        let op = add_op(&state, &person, s, 1);
        assert!(check(&person, &state, &op).is_ok());
    }

    #[test]
    fn a_need_of_zero_units_or_without_a_resource_is_refused() {
        let state = State::default();
        let person = Actor::person();
        let mut s = Spec::new("x");
        s.needs =
            vec![Need { resource: "heavy".to_string(), units: 1 }, Need { resource: "gpu".to_string(), units: 0 }];
        let op = add_op(&state, &person, s.clone(), 1);
        assert_eq!(check(&person, &state, &op).unwrap_err(), "gpu: a need of 0 units");
        s.needs = vec![Need { resource: String::new(), units: 1 }];
        let op = add_op(&state, &person, s, 1);
        assert_eq!(check(&person, &state, &op).unwrap_err(), "the resource name must not be empty");
    }

    #[test]
    fn an_edit_that_creates_a_cycle_is_refused_with_its_path() {
        let mut state = State::default();
        let person = Actor::person();
        add(&mut state, "one", &[]);
        add(&mut state, "two", &[]);
        add(&mut state, "three", &[]);
        add(&mut state, "four", &[]);
        add(&mut state, "five", &[3]);
        let op = Op::Edit { id: q(3), spec: spec("three", &[5]), at_ms: 1 };
        assert_eq!(check(&person, &state, &op).unwrap_err(), "after creates a cycle: q3 -> q5 -> q3");
        assert_eq!(apply(&mut state, &op).unwrap_err(), "after creates a cycle: q3 -> q5 -> q3");
    }

    #[test]
    fn a_longer_cycle_is_named_by_its_shortest_path() {
        let mut state = State::default();
        add(&mut state, "one", &[]);
        add(&mut state, "two", &[1]);
        add(&mut state, "three", &[2]);
        add(&mut state, "four", &[3, 1]);
        let op = Op::Edit { id: q(1), spec: spec("one", &[4]), at_ms: 1 };
        assert_eq!(apply(&mut state, &op).unwrap_err(), "after creates a cycle: q1 -> q4 -> q1");
        let op = Op::Edit { id: q(2), spec: spec("two", &[4]), at_ms: 1 };
        assert_eq!(apply(&mut state, &op).unwrap_err(), "after creates a cycle: q2 -> q4 -> q3 -> q2");
        let fine = Op::Edit { id: q(1), spec: spec("one", &[]), at_ms: 1 };
        assert!(apply(&mut state, &fine).is_ok());
    }

    #[test]
    fn an_added_item_is_ready_only_when_every_dep_is_done() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        assert_eq!(status(&state, one), Status::Ready);
        let two = add(&mut state, "two", &[1]);
        assert_eq!(status(&state, two), Status::Pending);
        put(&mut state, one, Status::Done);
        let three = add(&mut state, "three", &[1]);
        assert_eq!(status(&state, three), Status::Ready);
        let item = state.item(three).unwrap();
        assert_eq!((item.added_ms, item.since_ms, item.attempts, item.token.is_none()), (1000, 1000, 0, true));
    }

    #[test]
    fn an_edit_is_only_for_pending_or_ready_items_and_recomputes_the_status() {
        let mut state = State::default();
        let person = Actor::person();
        let one = add(&mut state, "one", &[]);
        let two = add(&mut state, "two", &[]);
        run(&mut state, &person, &Op::Edit { id: two, spec: spec("two", &[1]), at_ms: 2000 }).unwrap();
        let item = state.item(two).unwrap();
        assert_eq!((item.status, item.since_ms, item.spec.title.as_str()), (Status::Pending, 2000, "two"));
        run(&mut state, &person, &Op::Edit { id: two, spec: spec("two again", &[]), at_ms: 3000 }).unwrap();
        assert_eq!(status(&state, two), Status::Ready);
        run(&mut state, &person, &Op::Edit { id: two, spec: spec("retitled", &[]), at_ms: 4000 }).unwrap();
        assert_eq!(state.item(two).unwrap().since_ms, 3000);
        for st in Status::ALL {
            put(&mut state, one, st);
            let ok = check(&person, &state, &Op::Edit { id: one, spec: spec("one", &[]), at_ms: 5 }).is_ok();
            assert_eq!(ok, matches!(st, Status::Pending | Status::Ready), "{}", st.word());
        }
    }

    #[test]
    fn accepting_an_item_releases_its_dependents_to_ready() {
        let mut state = State::default();
        let person = Actor::person();
        let one = add(&mut state, "one", &[]);
        let two = add(&mut state, "two", &[]);
        let after_one = add(&mut state, "after one", &[1]);
        let after_both = add(&mut state, "after both", &[1, 2]);
        put(&mut state, one, Status::Waiting(Wait::NeedsReview));
        run(&mut state, &person, &Op::Accept { id: one, at_ms: 5000 }).unwrap();
        assert_eq!(status(&state, one), Status::Done);
        assert_eq!(state.item(one).unwrap().since_ms, 5000);
        let released = state.item(after_one).unwrap();
        assert_eq!((released.status, released.since_ms), (Status::Ready, 5000));
        assert_eq!(status(&state, after_both), Status::Pending);
        put(&mut state, two, Status::Stopped(Stop::Lost));
        run(&mut state, &person, &Op::Accept { id: two, at_ms: 6000 }).unwrap();
        assert_eq!(status(&state, after_both), Status::Ready);
        assert_eq!(state.item(after_one).unwrap().since_ms, 5000);
    }

    #[test]
    fn an_observed_done_releases_dependents_to_ready() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        let two = add(&mut state, "two", &[1]);
        started(&mut state, one, 2000);
        observe(&mut state, one, Status::Running, 3000).unwrap();
        observe(&mut state, one, Status::Done, 4000).unwrap();
        assert_eq!(status(&state, one), Status::Done);
        let item = state.item(two).unwrap();
        assert_eq!((item.status, item.since_ms), (Status::Ready, 4000));
    }

    #[test]
    fn cancelling_leaves_dependents_pending() {
        let mut state = State::default();
        let person = Actor::person();
        let one = add(&mut state, "one", &[]);
        let two = add(&mut state, "two", &[1]);
        run(&mut state, &person, &Op::Cancel { id: one, at_ms: 2000 }).unwrap();
        let item = state.item(one).unwrap();
        assert_eq!((item.status, item.since_ms, item.why.as_str()), (Status::Cancelled, 2000, ""));
        assert_eq!(status(&state, two), Status::Pending);
    }

    #[test]
    fn cancelling_a_started_item_says_the_worker_goes_on() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        started(&mut state, one, 2000);
        observe(&mut state, one, Status::Running, 2500).unwrap();
        run(&mut state, &Actor::person(), &Op::Cancel { id: one, at_ms: 3000 }).unwrap();
        let item = state.item(one).unwrap();
        assert_eq!(item.status, Status::Cancelled);
        assert_eq!(item.why, "cancelled while running: the worker goes on; close it yourself");
    }

    #[test]
    fn a_final_item_cannot_be_cancelled() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        for st in [Status::Done, Status::Cancelled] {
            put(&mut state, one, st);
            let err = check(&Actor::person(), &state, &Op::Cancel { id: one, at_ms: 5 }).unwrap_err();
            assert_eq!(err, format!("q1 is already {}", st.word()));
        }
        assert_eq!(apply(&mut state, &Op::Cancel { id: q(9), at_ms: 5 }).unwrap_err(), "q9: no such item");
    }

    #[test]
    fn accept_is_only_for_blocked_needs_review_no_report_or_stopped_items() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        for st in Status::ALL {
            put(&mut state, one, st);
            let ok = check(&Actor::person(), &state, &Op::Accept { id: one, at_ms: 5 }).is_ok();
            let expected =
                matches!(st, Status::Waiting(Wait::Blocked | Wait::NeedsReview | Wait::NoReport) | Status::Stopped(_));
            assert_eq!(ok, expected, "{}", st.word());
        }
    }

    #[test]
    fn requeue_is_only_for_stopped_items() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        for st in Status::ALL {
            put(&mut state, one, st);
            let ok = check(&Actor::person(), &state, &Op::Requeue { id: one, at_ms: 5 }).is_ok();
            assert_eq!(ok, matches!(st, Status::Stopped(_)), "{}", st.word());
        }
    }

    #[test]
    fn a_requeue_keeps_attempts_and_clears_the_start() {
        let mut state = State::default();
        let person = Actor::person();
        let one = add(&mut state, "one", &[]);
        let two = add(&mut state, "two", &[]);
        let three = add(&mut state, "three", &[1]);
        started(&mut state, two, 2000);
        observe(&mut state, two, Status::Stopped(Stop::Lost), 3000).unwrap();
        run(&mut state, &person, &Op::Requeue { id: two, at_ms: 4000 }).unwrap();
        let item = state.item(two).unwrap();
        assert_eq!((item.status, item.since_ms, item.attempts), (Status::Ready, 4000, 1));
        assert_eq!(
            (item.token, item.task.as_deref(), item.branch.as_deref(), item.host_used.as_deref()),
            (None, None, None, None)
        );
        put(&mut state, one, Status::Running);
        put(&mut state, three, Status::Stopped(Stop::StartRefused));
        run(&mut state, &person, &Op::Requeue { id: three, at_ms: 5000 }).unwrap();
        assert_eq!(status(&state, three), Status::Pending);
    }

    #[test]
    fn starting_needs_a_ready_item_and_the_next_token() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        let two = add(&mut state, "two", &[1]);
        state.next_token = 41;
        let wrong = Op::Starting { id: one, token: 41, host: "local".to_string(), at_ms: 5 };
        assert_eq!(check(&Actor::Runner, &state, &wrong).unwrap_err(), "the start token must be 42, not 41");
        let pending = starting_op(&state, two, 5);
        assert_eq!(check(&Actor::Runner, &state, &pending).unwrap_err(), "q2 is pending: only a ready item can start");
        for st in Status::ALL {
            put(&mut state, one, st);
            let ok = check(&Actor::Runner, &state, &starting_op(&state, one, 5)).is_ok();
            assert_eq!(ok, st == Status::Ready, "{}", st.word());
        }
        put(&mut state, one, Status::Ready);
        let op = Op::Starting { id: one, token: 42, host: "pauli".to_string(), at_ms: 7000 };
        run(&mut state, &Actor::Runner, &op).unwrap();
        let item = state.item(one).unwrap();
        assert_eq!((item.status, item.since_ms, item.token, item.attempts), (Status::Starting, 7000, Some(42), 1));
        assert_eq!(item.host_used.as_deref(), Some("pauli"));
        assert_eq!((state.next_token, state.starts_ms.clone()), (42, vec![7000]));
    }

    #[test]
    fn starting_prunes_starts_older_than_an_hour() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        state.starts_ms = vec![10, 500, HOUR_MS + 400, HOUR_MS + 600];
        start(&mut state, one, HOUR_MS + 500);
        assert_eq!(state.starts_ms, vec![HOUR_MS + 400, HOUR_MS + 600, HOUR_MS + 500]);
        assert_eq!(state.starts_within_hour(HOUR_MS + 500), 3);
    }

    #[test]
    fn starting_is_refused_while_paused() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        let pause = Op::Pause { grade: Grade::Person, by: "person".to_string(), reason: String::new(), at_ms: 5 };
        run(&mut state, &Actor::person(), &pause).unwrap();
        let err = check(&Actor::Runner, &state, &starting_op(&state, one, 6)).unwrap_err();
        assert_eq!(err, "paused by person: no new start");
    }

    #[test]
    fn started_and_start_refused_need_the_items_token_while_starting() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        let early = Op::Started { id: one, token: 1, task: "t1".to_string(), branch: "b".to_string(), at_ms: 5 };
        assert_eq!(check(&Actor::Runner, &state, &early).unwrap_err(), "q1 is ready, not starting");
        let token = start(&mut state, one, 2000);
        let other = Op::StartRefused { id: one, token: token + 1, why: "x".to_string(), at_ms: 5 };
        assert_eq!(check(&Actor::Runner, &state, &other).unwrap_err(), "q1 started with another token than 2");
        let op = Op::Started { id: one, token, task: "t12".to_string(), branch: "haetty/t12".to_string(), at_ms: 3000 };
        run(&mut state, &Actor::Runner, &op).unwrap();
        let item = state.item(one).unwrap();
        assert_eq!((item.status, item.since_ms), (Status::Starting, 2000));
        assert_eq!((item.task.as_deref(), item.branch.as_deref()), (Some("t12"), Some("haetty/t12")));
        assert_eq!(check(&Actor::Runner, &state, &op).unwrap_err(), "q1 already has its task recorded");
    }

    #[test]
    fn a_refused_start_stops_the_item_with_its_reason() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        let token = start(&mut state, one, 2000);
        let op = Op::StartRefused { id: one, token, why: "no worktree".to_string(), at_ms: 3000 };
        run(&mut state, &Actor::Runner, &op).unwrap();
        let item = state.item(one).unwrap();
        assert_eq!(
            (item.status, item.since_ms, item.why.as_str()),
            (Status::Stopped(Stop::StartRefused), 3000, "no worktree")
        );
        assert!(check(&Actor::Runner, &state, &op).is_err());
    }

    #[test]
    fn observations_follow_the_status_rules() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        for from in Status::ALL {
            for to in Status::ALL {
                put(&mut state, one, from);
                let ok = check(&Actor::Runner, &state, &Op::Observed { id: one, status: to, at_ms: 5 }).is_ok();
                let started = !matches!(from, Status::Pending | Status::Ready) && !from.is_final();
                let expected = started
                    && match to {
                        Status::Ready => from == Status::Starting,
                        Status::Pending | Status::Starting | Status::Cancelled => false,
                        _ => true,
                    };
                assert_eq!(ok, expected, "{} -> {}", from.word(), to.word());
            }
        }
        put(&mut state, one, Status::Done);
        let err =
            check(&Actor::Runner, &state, &Op::Observed { id: one, status: Status::Running, at_ms: 5 }).unwrap_err();
        assert_eq!(err, "q1 is done: a final item is not observed");
        put(&mut state, one, Status::Stopped(Stop::Lost));
        assert!(check(&Actor::Runner, &state, &Op::Observed { id: one, status: Status::Done, at_ms: 5 }).is_ok());
        let err =
            check(&Actor::Runner, &state, &Op::Observed { id: one, status: Status::Starting, at_ms: 5 }).unwrap_err();
        assert_eq!(err, "q1 is lost: it cannot be observed as starting");
    }

    #[test]
    fn an_observed_ready_undoes_a_start_that_never_happened_and_keeps_attempts() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        started(&mut state, one, 2000);
        observe(&mut state, one, Status::Ready, 3000).unwrap();
        let item = state.item(one).unwrap();
        assert_eq!((item.status, item.since_ms, item.attempts), (Status::Ready, 3000, 1));
        assert_eq!((item.token, item.task.as_deref(), item.host_used.as_deref()), (None, None, None));
        assert_eq!(state.next_token, 1);
        start(&mut state, one, 4000);
        assert_eq!(state.item(one).unwrap().attempts, 2);
        assert_eq!(state.item(one).unwrap().token, Some(2));
    }

    #[test]
    fn a_lost_worker_that_is_alive_again_maps_back_to_a_live_status() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        started(&mut state, one, 2000);
        observe(&mut state, one, Status::Stopped(Stop::Lost), 3000).unwrap();
        assert!(observe(&mut state, one, Status::Starting, 3500).is_err());
        observe(&mut state, one, Status::Running, 4000).unwrap();
        let item = state.item(one).unwrap();
        assert_eq!((item.status, item.since_ms, item.attempts), (Status::Running, 4000, 1));
    }

    #[test]
    fn an_unchanged_observation_keeps_since() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        started(&mut state, one, 2000);
        observe(&mut state, one, Status::Running, 3000).unwrap();
        observe(&mut state, one, Status::Running, 4000).unwrap();
        assert_eq!(state.item(one).unwrap().since_ms, 3000);
    }

    #[test]
    fn leases_take_the_next_id_and_give_back_only_known_leases() {
        let mut state = State::default();
        let planner = client(Grade::Plan, "plan");
        let take = |lease: u64, units: u32, item: Option<ItemId>| Op::Take {
            lease,
            resource: "heavy".to_string(),
            units,
            item,
            pid: 4242,
            at_ms: 900,
        };
        assert_eq!(check(&planner, &state, &take(2, 1, None)).unwrap_err(), "the new lease must be 1, not 2");
        assert_eq!(check(&planner, &state, &take(1, 0, None)).unwrap_err(), "heavy: a lease of 0 units");
        assert_eq!(check(&planner, &state, &take(1, 1, Some(q(3)))).unwrap_err(), "q3: no such item");
        let empty = Op::Take { lease: 1, resource: String::new(), units: 1, item: None, pid: 1, at_ms: 1 };
        assert_eq!(check(&planner, &state, &empty).unwrap_err(), "the resource name must not be empty");
        run(&mut state, &planner, &take(1, 5, None)).unwrap();
        run(&mut state, &planner, &take(2, 1, None)).unwrap();
        assert_eq!(state.next_lease, 2);
        assert_eq!(
            state.leases[0],
            Lease { id: 1, resource: "heavy".to_string(), units: 5, item: None, pid: 4242, since_ms: 900 }
        );
        assert_eq!(state.used("heavy"), 6);
        run(&mut state, &planner, &Op::Give { lease: 1, at_ms: 950 }).unwrap();
        assert_eq!(state.leases.iter().map(|l| l.id).collect::<Vec<_>>(), vec![2]);
        assert_eq!(check(&planner, &state, &Op::Give { lease: 1, at_ms: 960 }).unwrap_err(), "lease 1: no such lease");
        assert_eq!(check(&planner, &state, &take(2, 1, None)).unwrap_err(), "the new lease must be 3, not 2");
    }

    #[test]
    fn every_applied_op_increments_seq_and_a_refused_op_changes_nothing() {
        let mut state = State::default();
        add(&mut state, "one", &[]);
        add(&mut state, "two", &[]);
        assert_eq!(state.seq, 2);
        let before = state.clone();
        assert!(apply(&mut state, &Op::Accept { id: q(1), at_ms: 5 }).is_err());
        assert!(apply(&mut state, &Op::Give { lease: 3, at_ms: 5 }).is_err());
        assert_eq!(state, before);
        start(&mut state, q(1), 6);
        assert_eq!(state.seq, 3);
    }

    #[test]
    fn apply_does_not_depend_on_who_wrote_the_op() {
        let mut state = State::default();
        let op = Op::Add { id: q(1), spec: Spec::new("x"), by: "eye".to_string(), grade: Grade::Observe, at_ms: 5 };
        assert!(check(&client(Grade::Observe, "eye"), &state, &op).is_err());
        apply(&mut state, &op).unwrap();
        assert_eq!(state.item(q(1)).unwrap().by_grade, Grade::Observe);
    }

    #[test]
    fn replay_skips_failing_ops_with_a_note_naming_kind_item_and_error() {
        let mut state = State::default();
        let ops = vec![
            Op::Add { id: q(1), spec: Spec::new("one"), by: "person".to_string(), grade: Grade::Person, at_ms: 1 },
            Op::Accept { id: q(1), at_ms: 2 },
            Op::Give { lease: 4, at_ms: 3 },
            Op::Resume { grade: Grade::Person, at_ms: 4 },
            Op::Starting { id: q(1), token: 1, host: "local".to_string(), at_ms: 5 },
        ];
        let notes = replay(&mut state, &ops);
        assert_eq!(
            notes,
            vec![
                "skipped accept q1: q1 is ready: only a blocked, needs_review, no_report or stopped item can be accepted"
                    .to_string(),
                "skipped give lease 4: lease 4: no such lease".to_string(),
                "skipped resume: the queue is not paused".to_string(),
            ]
        );
        assert_eq!(state.seq, 2);
        assert_eq!(status(&state, q(1)), Status::Starting);
    }

    #[test]
    fn replay_of_a_checked_journal_reproduces_the_state() {
        let mut state = State::default();
        let mut journal = Vec::new();
        let person = Actor::person();
        let planner = client(Grade::Plan, "plan");
        let proposer = client(Grade::Propose, "bot");
        let mut send = |state: &mut State, actor: &Actor, op: Op| {
            check(actor, state, &op).unwrap();
            apply(state, &op).unwrap();
            journal.push(op);
        };
        let mut base_spec = spec("base", &[]);
        base_spec.needs = vec![Need { resource: "heavy".to_string(), units: 1 }];
        base_spec.host = Host::Named("pauli".to_string());
        let op = add_op(&state, &planner, base_spec, 100);
        send(&mut state, &planner, op);
        let mut child = spec("child", &[1]);
        child.base = Base::After(q(1));
        let op = add_op(&state, &planner, child, 110);
        send(&mut state, &planner, op);
        let op = add_op(&state, &proposer, proposal("idea"), 120);
        send(&mut state, &proposer, op);
        let op = add_op(&state, &person, spec("solo", &[]), 130);
        send(&mut state, &person, op);
        let op = starting_op(&state, q(1), 200);
        send(&mut state, &Actor::Runner, op);
        send(
            &mut state,
            &Actor::Runner,
            Op::Started { id: q(1), token: 1, task: "t1".to_string(), branch: "haetty/t1".to_string(), at_ms: 210 },
        );
        send(&mut state, &Actor::Runner, Op::Observed { id: q(1), status: Status::Running, at_ms: 220 });
        send(
            &mut state,
            &planner,
            Op::Take { lease: 1, resource: "heavy".to_string(), units: 1, item: Some(q(1)), pid: 77, at_ms: 230 },
        );
        send(
            &mut state,
            &proposer,
            Op::Pause { grade: Grade::Propose, by: "bot".to_string(), reason: "look".to_string(), at_ms: 240 },
        );
        send(&mut state, &planner, Op::Resume { grade: Grade::Plan, at_ms: 250 });
        send(&mut state, &Actor::Runner, Op::Give { lease: 1, at_ms: 260 });
        send(&mut state, &Actor::Runner, Op::Observed { id: q(1), status: Status::Done, at_ms: 270 });
        let op = starting_op(&state, q(4), 280);
        send(&mut state, &Actor::Runner, op);
        send(
            &mut state,
            &Actor::Runner,
            Op::StartRefused { id: q(4), token: 2, why: "disk full".to_string(), at_ms: 290 },
        );
        send(&mut state, &person, Op::Requeue { id: q(4), at_ms: 300 });
        send(&mut state, &proposer, Op::Cancel { id: q(3), at_ms: 310 });
        send(&mut state, &planner, Op::Edit { id: q(2), spec: spec("child edited", &[1]), at_ms: 320 });
        let op = starting_op(&state, q(2), 330);
        send(&mut state, &Actor::Runner, op);
        send(&mut state, &Actor::Runner, Op::Observed { id: q(2), status: Status::Waiting(Wait::Blocked), at_ms: 340 });
        send(&mut state, &planner, Op::Accept { id: q(2), at_ms: 350 });
        let mut replayed = State::default();
        let notes = replay(&mut replayed, &journal);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(replayed, state);
        assert_eq!(state.seq, 20);
        assert_eq!(status(&state, q(2)), Status::Done);
        assert_eq!(status(&state, q(4)), Status::Ready);
    }

    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            self.0 >> 33
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n.max(1)
        }
    }

    fn pick_id(rng: &mut Lcg, state: &State, fits: impl Fn(Status) -> bool) -> ItemId {
        let fitting: Vec<ItemId> = state.items.iter().filter(|i| fits(i.status)).map(|i| i.id).collect();
        if fitting.is_empty() || rng.below(10) == 0 {
            ItemId(u32::try_from(rng.below(u64::from(state.next_id) + 1) + 1).unwrap())
        } else {
            fitting[usize::try_from(rng.below(fitting.len() as u64)).unwrap()]
        }
    }

    fn generated_spec(rng: &mut Lcg, state: &State) -> Spec {
        let mut s = Spec::new(if rng.below(12) == 0 { "" } else { "work" });
        for _ in 0..rng.below(3) {
            s.after.push(ItemId(u32::try_from(rng.below(u64::from(state.next_id) + 2) + 1).unwrap()));
        }
        if rng.below(3) == 0 {
            if let Some(&first) = s.after.first() {
                s.base = Base::After(first);
            }
        }
        if rng.below(3) == 0 {
            s.needs = vec![Need { resource: "heavy".to_string(), units: u32::try_from(rng.below(3)).unwrap() }];
        }
        if rng.below(2) == 0 {
            s.accept = Accept::Review;
        }
        s
    }

    fn generated_op(rng: &mut Lcg, state: &State, at_ms: Ms) -> (Actor, Op) {
        let person = Actor::person();
        let grade = Grade::ALL[usize::try_from(rng.below(4)).unwrap()];
        let live = |s: Status| s.holds_open() || matches!(s, Status::Stopped(_));
        match rng.below(40) {
            0..=5 => {
                let s = generated_spec(rng, state);
                (person.clone(), add_op(state, &person, s, at_ms))
            }
            6..=7 => {
                let id = pick_id(rng, state, |s| matches!(s, Status::Pending | Status::Ready));
                (person, Op::Edit { id, spec: generated_spec(rng, state), at_ms })
            }
            8 => (person, Op::Cancel { id: pick_id(rng, state, |s| !s.is_final()), at_ms }),
            9..=11 => (person, Op::Accept { id: pick_id(rng, state, |s| s.for_person()), at_ms }),
            12..=13 => (person, Op::Requeue { id: pick_id(rng, state, |s| matches!(s, Status::Stopped(_))), at_ms }),
            14 => (client(grade, "c"), Op::Pause { grade, by: "c".to_string(), reason: String::new(), at_ms }),
            15..=16 => (client(grade, "c"), Op::Resume { grade, at_ms }),
            17..=21 => {
                let id = pick_id(rng, state, |s| s == Status::Ready);
                let token = state.next_token + 1 + rng.below(8) / 7;
                (Actor::Runner, Op::Starting { id, token, host: "local".to_string(), at_ms })
            }
            22..=24 => {
                let id = pick_id(rng, state, |s| s == Status::Starting);
                let token = state.item(id).and_then(|i| i.token).unwrap_or(0) + rng.below(8) / 7;
                (Actor::Runner, Op::Started { id, token, task: "t".to_string(), branch: "b".to_string(), at_ms })
            }
            25 => {
                let id = pick_id(rng, state, |s| s == Status::Starting);
                let token = state.item(id).and_then(|i| i.token).unwrap_or(0);
                (Actor::Runner, Op::StartRefused { id, token, why: "w".to_string(), at_ms })
            }
            26..=33 => {
                let id = pick_id(rng, state, live);
                let to = Status::ALL[usize::try_from(rng.below(15)).unwrap()];
                (Actor::Runner, Op::Observed { id, status: to, at_ms })
            }
            34..=36 => {
                let lease = state.next_lease + rng.below(8) / 7;
                let item = if rng.below(2) == 0 { None } else { Some(pick_id(rng, state, live)) };
                let op = Op::Take { lease, resource: "heavy".to_string(), units: 1, item, pid: 1, at_ms };
                (Actor::Runner, op)
            }
            _ => (Actor::Runner, Op::Give { lease: rng.below(state.next_lease + 2), at_ms }),
        }
    }

    #[test]
    fn replay_of_generated_journals_reproduces_the_state() {
        for seed in 1..40u64 {
            let mut rng = Lcg(seed);
            let mut state = State::default();
            let mut journal = Vec::new();
            let mut with_refused = Vec::new();
            let mut refused = 0;
            let mut at_ms = 0;
            for _ in 0..400 {
                at_ms += rng.below(20 * 60_000);
                let (actor, op) = generated_op(&mut rng, &state, at_ms);
                with_refused.push(op.clone());
                if check(&actor, &state, &op).is_ok() {
                    apply(&mut state, &op).unwrap();
                    journal.push(op);
                } else if apply(&mut state.clone(), &op).is_ok() {
                    with_refused.pop();
                } else {
                    refused += 1;
                }
            }
            let mut replayed = State::default();
            assert!(replay(&mut replayed, &journal).is_empty());
            assert_eq!(replayed, state, "seed {seed}");
            let mut noisy = State::default();
            assert_eq!(replay(&mut noisy, &with_refused).len(), refused);
            assert_eq!(noisy, state, "seed {seed}");
            assert!(state.items.iter().all(|i| i.status != Status::Ready || state.deps_done(i)));
            assert!(state.starts_ms.windows(2).all(|w| w[0] <= w[1]));
        }
    }

    #[test]
    fn a_base_or_host_that_the_store_could_not_read_back_the_same_is_refused() {
        let mut state = State::default();
        let person = Actor::person();
        add(&mut state, "one", &[]);
        let cases: [(Base, Host, &str); 5] = [
            (Base::Branch(String::new()), Host::Local, "the base branch must not be empty"),
            (
                Base::Branch("@q1".to_string()),
                Host::Local,
                "the base branch \"@q1\" must not start with @ (an item's branch is written @qN)",
            ),
            (Base::Branch("main".to_string()), Host::Named(String::new()), "the host name must not be empty"),
            (
                Base::Branch("main".to_string()),
                Host::Named("local".to_string()),
                "the host name \"local\" is kept for the local host",
            ),
            (
                Base::Branch("main".to_string()),
                Host::Named("pauli; rm -rf".to_string()),
                "the host name \"pauli; rm -rf\" must be 1 to 64 letters, digits, dots, dashes or underscores",
            ),
        ];
        for (base, host, message) in cases {
            let mut s = spec("odd", &[]);
            s.base = base;
            s.host = host;
            let op = add_op(&state, &person, s.clone(), 5);
            assert_eq!(check(&person, &state, &op).unwrap_err(), message);
            assert_eq!(apply(&mut state.clone(), &op).unwrap_err(), message);
            let edit = Op::Edit { id: q(1), spec: s, at_ms: 5 };
            assert_eq!(check(&person, &state, &edit).unwrap_err(), message);
        }
        let mut fine = spec("fine", &[1]);
        fine.base = Base::Branch("feature/a@b".to_string());
        fine.host = Host::Named("dirac.lab-2_x".to_string());
        assert!(check(&person, &state, &add_op(&state, &person, fine, 5)).is_ok());
    }

    #[test]
    fn resource_host_and_task_names_are_words_and_never_free_text() {
        let mut state = State::default();
        let person = Actor::person();
        let id = add(&mut state, "one", &[]);
        let long = "h".repeat(NAME_MAX + 1);
        for bad in ["heavy:1", "a,b", "x=y", "two words", "esc\u{1b}[31m", long.as_str(), "über"] {
            let mut s = Spec::new("x");
            s.needs = vec![Need { resource: bad.to_string(), units: 1 }];
            assert!(check(&person, &state, &add_op(&state, &person, s, 5)).unwrap_err().contains("resource name"));
            let take = Op::Take { lease: 1, resource: bad.to_string(), units: 1, item: None, pid: 1, at_ms: 5 };
            assert!(check(&person, &state, &take).unwrap_err().contains("resource name"), "{bad}");
            let starting = Op::Starting { id, token: 1, host: bad.to_string(), at_ms: 5 };
            assert!(check(&Actor::Runner, &state, &starting).unwrap_err().contains("host name"), "{bad}");
        }
        assert!(check_name("resource", &"h".repeat(NAME_MAX)).is_ok());
        let token = start(&mut state, id, 5);
        let started = |task: &str| Op::Started {
            id,
            token,
            task: task.to_string(),
            branch: "free branch text".to_string(),
            at_ms: 6,
        };
        assert!(check(&Actor::Runner, &state, &started("t12 is done")).unwrap_err().contains("task name"));
        assert!(check(&Actor::Runner, &state, &started("t12")).is_ok());
    }

    #[test]
    fn a_worker_started_for_an_item_cancelled_while_starting_is_still_recorded() {
        let mut state = State::default();
        let id = add(&mut state, "one", &[]);
        let token = start(&mut state, id, 100);
        run(&mut state, &Actor::person(), &Op::Cancel { id, at_ms: 101 }).unwrap();
        let started = Op::Started { id, token, task: "t9".to_string(), branch: "b9".to_string(), at_ms: 102 };
        run(&mut state, &Actor::Runner, &started).unwrap();
        let item = state.item(id).unwrap();
        assert_eq!(
            (item.status, item.task.as_deref(), item.branch.as_deref()),
            (Status::Cancelled, Some("t9"), Some("b9"))
        );
        assert_eq!(item.why, "cancelled while starting: the worker goes on; close it yourself");
        assert_eq!(check(&Actor::Runner, &state, &started).unwrap_err(), "q1 is cancelled, not starting");
        let refused = Op::StartRefused { id, token, why: "late".to_string(), at_ms: 103 };
        assert!(check(&Actor::Runner, &state, &refused).unwrap_err().contains("cancelled, not starting"));
    }

    #[test]
    fn a_start_refused_for_an_item_cancelled_while_starting_says_no_worker_goes_on() {
        let mut state = State::default();
        let id = add(&mut state, "one", &[]);
        let token = start(&mut state, id, 100);
        run(&mut state, &Actor::person(), &Op::Cancel { id, at_ms: 101 }).unwrap();
        let refused = Op::StartRefused { id, token, why: "worktree exists".to_string(), at_ms: 102 };
        run(&mut state, &Actor::Runner, &refused).unwrap();
        let item = state.item(id).unwrap();
        assert_eq!((item.status, item.since_ms), (Status::Cancelled, 101));
        assert_eq!(item.why, "cancelled while starting; the start was refused: worktree exists");
        let wrong = Op::Started { id, token: token + 1, task: "t1".to_string(), branch: "b".to_string(), at_ms: 103 };
        assert!(check(&Actor::Runner, &state, &wrong).unwrap_err().contains("another token"));
    }

    #[test]
    fn an_item_cancelled_before_it_started_takes_no_start_record() {
        let mut state = State::default();
        let id = add(&mut state, "one", &[]);
        run(&mut state, &Actor::person(), &Op::Cancel { id, at_ms: 101 }).unwrap();
        let started = Op::Started { id, token: 1, task: "t1".to_string(), branch: "b".to_string(), at_ms: 102 };
        assert_eq!(check(&Actor::Runner, &state, &started).unwrap_err(), "q1 is cancelled, not starting");
    }

    #[test]
    fn a_client_of_a_lower_grade_with_the_same_name_does_not_own_the_items() {
        let mut state = State::default();
        let id = add(&mut state, "persons own", &[]);
        let fake = client(Grade::Plan, "person");
        let err = check(&fake, &state, &Op::Cancel { id, at_ms: 5 }).unwrap_err();
        assert_eq!(err, "q1 was added with grade person; grade plan may not change it");
        assert!(check(&fake, &state, &Op::Edit { id, spec: Spec::new("x"), at_ms: 5 }).is_err());
        put(&mut state, id, Status::Stopped(Stop::Lost));
        assert!(check(&fake, &state, &Op::Requeue { id, at_ms: 5 }).is_err());
        assert!(check(&fake, &state, &Op::Accept { id, at_ms: 5 }).is_err());
        let promoted = client(Grade::Plan, "bot");
        let proposed = add_as(&mut state, &client(Grade::Propose, "bot"), proposal("p"));
        assert!(check(&promoted, &state, &Op::Cancel { id: proposed, at_ms: 5 }).is_ok());
    }

    #[test]
    fn only_the_person_may_drop_a_review_from_an_item() {
        let mut state = State::default();
        let planner = client(Grade::Plan, "lead");
        let id = add_as(&mut state, &planner, Spec::new("x"));
        let mut reviewed = Spec::new("x");
        reviewed.accept = Accept::Review;
        run(&mut state, &Actor::person(), &Op::Edit { id, spec: reviewed.clone(), at_ms: 2 }).unwrap();
        let err = check(&planner, &state, &Op::Edit { id, spec: Spec::new("x"), at_ms: 3 }).unwrap_err();
        assert_eq!(err, "q1 waits for the person's review; only the person may drop it");
        reviewed.title = "y".to_string();
        assert!(check(&planner, &state, &Op::Edit { id, spec: reviewed, at_ms: 3 }).is_ok());
        assert!(check(&Actor::person(), &state, &Op::Edit { id, spec: Spec::new("x"), at_ms: 3 }).is_ok());
        put(&mut state, id, Status::Waiting(Wait::Blocked));
        assert!(check(&planner, &state, &Op::Accept { id, at_ms: 4 }).is_err());
    }
}
