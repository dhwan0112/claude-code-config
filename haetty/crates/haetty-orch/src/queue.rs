use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::model::{
    Accept, Actor, Base, Brake, Grade, Host, Item, ItemId, Lease, Ms, Op, Spec, StartMode, State, Status, Stop, Wait,
    BRIEF_MAX, HOUR_MS,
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
        Op::Requeue { id, .. } | Op::Skip { id, .. } => {
            at_least(grade, Grade::Plan, op)?;
            owned(grade, name, state, *id)
        }
        Op::Approve { id, seen, .. } => {
            at_least(grade, Grade::Person, op)?;
            match seen {
                Some(_) => Ok(()),
                None => Err(format!(
                    "approve needs the version you saw: haetty orch approve {id} --seen V, V from haetty orch show {id}"
                )),
            }
        }
        Op::Hold { id, grade: carried, .. } | Op::Unhold { id, grade: carried, .. } => {
            at_least(grade, Grade::Plan, op)?;
            owned(grade, name, state, *id)?;
            if *carried != grade {
                Err(format!("a {} by {name} must carry grade {}", op.kind(), grade.word()))
            } else {
                Ok(())
            }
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

fn ended_why(how: &str, status: Status) -> String {
    if status == Status::Starting {
        format!("{how} while starting: the runner does not make a worker it has not made yet; one already made goes on")
    } else {
        format!("{how} while {}: the worker goes on; close it yourself", status.word())
    }
}

fn ended_while_starting(item: &Item) -> bool {
    matches!(item.status, Status::Cancelled | Status::Skipped) && item.token.is_some() && item.task.is_none()
}

pub fn approve_hint(id: ItemId) -> String {
    format!("haetty orch show {id}, then haetty orch approve {id} --seen VERSION")
}

pub const MAX_ATTEMPTS_KEY: &str = "orch-max-attempts";

fn holdable(item: &Item) -> Result<(), String> {
    match item.status {
        Status::Pending | Status::Ready => Ok(()),
        status if status.is_final() => Err(format!("{} is {}: it will not start", item.id, status.word())),
        status => Err(format!("{} is {}: haetty does not interrupt a worker; open its tab", item.id, status.word())),
    }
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
        Op::Requeue { id, max_attempts, .. } => {
            let item = find(state, *id)?;
            if !matches!(item.status, Status::Stopped(_)) {
                return Err(format!("{id} is {}: only a stopped item can be requeued", item.status.word()));
            }
            if item.status == Status::Stopped(Stop::GaveUp) && item.attempts >= *max_attempts {
                return Err(format!(
                    "{id} gave up after {} attempts: raise {MAX_ATTEMPTS_KEY} above {} to requeue it",
                    item.attempts, item.attempts
                ));
            }
            Ok(())
        }
        Op::Approve { id, seen, .. } => {
            let item = find(state, *id)?;
            if item.status.is_final() {
                return Err(format!("{id} is already {}", item.status.word()));
            }
            if item.approved {
                return Err(format!("{id} is already approved"));
            }
            match seen {
                Some(v) if *v != item.version => {
                    Err(format!("{id} changed after version {v}: read it again with haetty orch show {id}"))
                }
                _ => Ok(()),
            }
        }
        Op::Hold { id, grade, .. } => {
            let item = find(state, *id)?;
            holdable(item)?;
            match item.held {
                Some(by) if by >= *grade => Err(format!("{id} is already held with grade {}", by.word())),
                _ => Ok(()),
            }
        }
        Op::Unhold { id, grade, .. } => {
            let item = find(state, *id)?;
            match item.held {
                None => Err(format!("{id} is not held")),
                Some(by) if by > *grade => {
                    Err(format!("{id} was held with grade {}; grade {} may not release it", by.word(), grade.word()))
                }
                Some(_) => Ok(()),
            }
        }
        Op::Skip { id, .. } => {
            let item = find(state, *id)?;
            if item.status.is_final() {
                return Err(format!("{id} is already {}", item.status.word()));
            }
            Ok(())
        }
        Op::Pause { grade, .. } => match &state.brake {
            Some(brake) if brake.grade > *grade => {
                Err(format!("already paused by {} with grade {}", brake.by, brake.grade.word()))
            }
            Some(brake) if brake.is_stop() && *grade < Grade::Person => {
                Err(format!("stopped by {}: only the person may change a stop", brake.by))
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
            Some(brake) if brake.is_stop() && *grade < Grade::Person => {
                Err(format!("stopped by {}: only the person may resume after a stop", brake.by))
            }
            Some(_) => Ok(()),
        },
        Op::Starting { id, token, host, .. } => {
            let item = find(state, *id)?;
            if item.status != Status::Ready {
                return Err(format!("{id} is {}: only a ready item can start", item.status.word()));
            }
            if !item.approved {
                return Err(format!("{id} waits for the person's approval: {}", approve_hint(*id)));
            }
            if let Some(grade) = item.held {
                return Err(format!("{id} is held with grade {}: haetty orch resume {id}", grade.word()));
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
            if item.status != Status::Starting && !ended_while_starting(item) {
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
        Status::Ready | Status::Stopped(Stop::GaveUp) => from == Status::Starting,
        Status::Pending | Status::Starting | Status::Cancelled | Status::Skipped => false,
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
    if spec.brief_text.len() > BRIEF_MAX {
        return Err(format!("the brief is longer than {} KiB", BRIEF_MAX >> 10));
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
    after.iter().all(|d| state.item(*d).is_some_and(|i| i.status.satisfies_deps()))
}

fn gave_up_why(attempts: u32, max_attempts: u32) -> String {
    format!("gave up after {attempts} attempts ({MAX_ATTEMPTS_KEY} = {max_attempts})")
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
                approved: *grade == Grade::Person,
                held: None,
                version: 1,
            });
            state.next_id = id.0;
        }
        Op::Edit { id, spec, at_ms } => {
            let status = waiting_status(state, &spec.after);
            let item = find_mut(state, *id)?;
            item.spec = spec.clone();
            item.version = item.version.saturating_add(1);
            if item.by_grade < Grade::Person {
                item.approved = false;
            }
            set_status(item, status, *at_ms);
        }
        Op::Cancel { id, at_ms } => {
            let item = find_mut(state, *id)?;
            if item.status.holds_open() {
                item.why = ended_why("cancelled", item.status);
            }
            set_status(item, Status::Cancelled, *at_ms);
        }
        Op::Accept { id, at_ms } => {
            set_status(find_mut(state, *id)?, Status::Done, *at_ms);
            release(state, *at_ms);
        }
        Op::Requeue { id, max_attempts, at_ms } => {
            let status = waiting_status(state, &find(state, *id)?.spec.after);
            let item = find_mut(state, *id)?;
            if item.attempts >= *max_attempts {
                item.why = gave_up_why(item.attempts, *max_attempts);
                set_status(item, Status::Stopped(Stop::GaveUp), *at_ms);
            } else {
                clear_start(item);
                item.why.clear();
                set_status(item, status, *at_ms);
            }
        }
        Op::Approve { id, .. } => find_mut(state, *id)?.approved = true,
        Op::Hold { id, grade, .. } => find_mut(state, *id)?.held = Some(*grade),
        Op::Unhold { id, .. } => find_mut(state, *id)?.held = None,
        Op::Skip { id, at_ms } => {
            let item = find_mut(state, *id)?;
            if item.status.holds_open() {
                item.why = ended_why("skipped", item.status);
            }
            set_status(item, Status::Skipped, *at_ms);
            release(state, *at_ms);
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
            if matches!(item.status, Status::Cancelled | Status::Skipped) {
                item.why = format!("{} while starting; the start was refused: {why}", item.status.word());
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
                let item = find_mut(state, *id)?;
                if *status == Status::Stopped(Stop::GaveUp) {
                    item.why = format!("gave up after {} attempts; the last start never happened", item.attempts);
                }
                set_status(item, *status, *at_ms);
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
    use crate::model::{Limits, Need};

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
            Op::Requeue { id: q(1), max_attempts: u32::MAX, at_ms: 5 },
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
            Op::Requeue { id, max_attempts: u32::MAX, at_ms: 5 },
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
            let requeue = Op::Requeue { id, max_attempts: u32::MAX, at_ms: 5 };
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
        assert!(check(&person, &state, &Op::Requeue { id, max_attempts: u32::MAX, at_ms: 5 }).is_ok());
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
        for st in [Status::Done, Status::Cancelled, Status::Skipped] {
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
            let ok =
                check(&Actor::person(), &state, &Op::Requeue { id: one, max_attempts: u32::MAX, at_ms: 5 }).is_ok();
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
        run(&mut state, &person, &Op::Requeue { id: two, max_attempts: u32::MAX, at_ms: 4000 }).unwrap();
        let item = state.item(two).unwrap();
        assert_eq!((item.status, item.since_ms, item.attempts), (Status::Ready, 4000, 1));
        assert_eq!(
            (item.token, item.task.as_deref(), item.branch.as_deref(), item.host_used.as_deref()),
            (None, None, None, None)
        );
        put(&mut state, one, Status::Running);
        put(&mut state, three, Status::Stopped(Stop::StartRefused));
        run(&mut state, &person, &Op::Requeue { id: three, max_attempts: u32::MAX, at_ms: 5000 }).unwrap();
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
    fn an_item_that_waits_for_approval_or_is_held_cannot_be_journaled_as_starting() {
        let mut state = State::default();
        let plan = client(Grade::Plan, "llm");
        let one = add_as(&mut state, &plan, Spec::new("from the llm"));
        assert_eq!(
            check(&Actor::Runner, &state, &starting_op(&state, one, 5)).unwrap_err(),
            "q1 waits for the person's approval: haetty orch show q1, then haetty orch approve q1 --seen VERSION"
        );
        let mut replayed = state.clone();
        assert!(apply(&mut replayed, &starting_op(&state, one, 5)).is_err(), "a replay refuses it too");
        approve(&mut state, one, 6).unwrap();
        run(&mut state, &Actor::person(), &Op::Hold { id: one, grade: Grade::Person, at_ms: 7 }).unwrap();
        assert_eq!(
            check(&Actor::Runner, &state, &starting_op(&state, one, 8)).unwrap_err(),
            "q1 is held with grade person: haetty orch resume q1"
        );
        run(&mut state, &Actor::person(), &Op::Unhold { id: one, grade: Grade::Person, at_ms: 9 }).unwrap();
        assert!(check(&Actor::Runner, &state, &starting_op(&state, one, 10)).is_ok());
    }

    #[test]
    fn a_brief_longer_than_the_limit_is_refused_at_add_and_edit() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        let mut long = Spec::new("long");
        long.brief_text = "x".repeat(BRIEF_MAX + 1);
        let refused = add_op(&state, &Actor::person(), long.clone(), 5);
        assert_eq!(check(&Actor::person(), &state, &refused).unwrap_err(), "the brief is longer than 64 KiB");
        let edit = Op::Edit { id: one, spec: long, at_ms: 5 };
        assert_eq!(check(&Actor::person(), &state, &edit).unwrap_err(), "the brief is longer than 64 KiB");
        let mut fits = Spec::new("fits");
        fits.brief_text = "x".repeat(BRIEF_MAX);
        assert!(check(&Actor::person(), &state, &add_op(&state, &Actor::person(), fits, 5)).is_ok());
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
                        Status::Ready | Status::Stopped(Stop::GaveUp) => from == Status::Starting,
                        Status::Pending | Status::Starting | Status::Cancelled | Status::Skipped => false,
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
        send(&mut state, &person, Op::Approve { id: q(1), seen: Some(1), at_ms: 190 });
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
        send(&mut state, &person, Op::Requeue { id: q(4), max_attempts: u32::MAX, at_ms: 300 });
        send(&mut state, &proposer, Op::Cancel { id: q(3), at_ms: 310 });
        send(&mut state, &planner, Op::Edit { id: q(2), spec: spec("child edited", &[1]), at_ms: 320 });
        send(&mut state, &person, Op::Approve { id: q(2), seen: Some(2), at_ms: 325 });
        let op = starting_op(&state, q(2), 330);
        send(&mut state, &Actor::Runner, op);
        send(&mut state, &Actor::Runner, Op::Observed { id: q(2), status: Status::Waiting(Wait::Blocked), at_ms: 340 });
        send(&mut state, &planner, Op::Accept { id: q(2), at_ms: 350 });
        let mut replayed = State::default();
        let notes = replay(&mut replayed, &journal);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(replayed, state);
        assert_eq!(state.seq, 22);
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
        match rng.below(46) {
            0..=5 => {
                let s = generated_spec(rng, state);
                let adder = if rng.below(3) == 0 { client(Grade::Plan, "c") } else { person };
                let op = add_op(state, &adder, s, at_ms);
                (adder, op)
            }
            6..=7 => {
                let id = pick_id(rng, state, |s| matches!(s, Status::Pending | Status::Ready));
                (person, Op::Edit { id, spec: generated_spec(rng, state), at_ms })
            }
            8 => (person, Op::Cancel { id: pick_id(rng, state, |s| !s.is_final()), at_ms }),
            9..=11 => (person, Op::Accept { id: pick_id(rng, state, |s| s.for_person()), at_ms }),
            12..=13 => (
                person,
                Op::Requeue { id: pick_id(rng, state, |s| matches!(s, Status::Stopped(_))), max_attempts: 4, at_ms },
            ),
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
                let to = Status::ALL[usize::try_from(rng.below(Status::ALL.len() as u64)).unwrap()];
                (Actor::Runner, Op::Observed { id, status: to, at_ms })
            }
            34..=36 => {
                let lease = state.next_lease + rng.below(8) / 7;
                let item = if rng.below(2) == 0 { None } else { Some(pick_id(rng, state, live)) };
                let op = Op::Take { lease, resource: "heavy".to_string(), units: 1, item, pid: 1, at_ms };
                (Actor::Runner, op)
            }
            37..=39 => (Actor::Runner, Op::Give { lease: rng.below(state.next_lease + 2), at_ms }),
            40 => {
                let id = pick_id(rng, state, |s| !s.is_final());
                let version = state.item(id).map_or(1, |i| i.version);
                let seen = match rng.below(6) {
                    0 => None,
                    1 => Some(version + 1),
                    2 => Some(version.saturating_sub(1)),
                    _ => Some(version),
                };
                (person, Op::Approve { id, seen, at_ms })
            }
            41..=42 => {
                let id = pick_id(rng, state, |s| matches!(s, Status::Pending | Status::Ready));
                (client(grade, "c"), Op::Hold { id, grade, at_ms })
            }
            43 => (client(grade, "c"), Op::Unhold { id: pick_id(rng, state, |_| true), grade, at_ms }),
            _ => (person, Op::Skip { id: pick_id(rng, state, |s| !s.is_final()), at_ms }),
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
        assert_eq!(
            item.why,
            "cancelled while starting: the runner does not make a worker it has not made yet; one already made goes on"
        );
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
        assert!(check(&fake, &state, &Op::Requeue { id, max_attempts: u32::MAX, at_ms: 5 }).is_err());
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

    fn planner() -> Actor {
        client(Grade::Plan, "llm")
    }

    fn approved(state: &State, id: ItemId) -> bool {
        state.item(id).unwrap().approved
    }

    fn version(state: &State, id: ItemId) -> u64 {
        state.item(id).unwrap().version
    }

    fn approve(state: &mut State, id: ItemId, at_ms: Ms) -> Result<(), String> {
        let op = Op::Approve { id, seen: state.item(id).map(|i| i.version), at_ms };
        run(state, &Actor::person(), &op)
    }

    #[test]
    fn an_item_the_person_adds_is_approved_and_one_the_plan_adds_waits_for_approval() {
        let mut state = State::default();
        let mine = add(&mut state, "mine", &[]);
        let llm = add_as(&mut state, &planner(), Spec::new("llm"));
        let proposed = add_as(&mut state, &client(Grade::Propose, "bot"), proposal("bot"));
        assert!(approved(&state, mine));
        assert!(!approved(&state, llm));
        assert!(!approved(&state, proposed));
        approve(&mut state, llm, 7).unwrap();
        assert!(approved(&state, llm));
        assert_eq!(state.item(llm).unwrap().since_ms, 1000);
    }

    #[test]
    fn only_the_person_approves_and_only_an_item_that_is_not_final_or_approved_yet() {
        let mut state = State::default();
        let llm = add_as(&mut state, &planner(), Spec::new("llm"));
        let approve = Op::Approve { id: llm, seen: Some(1), at_ms: 5 };
        for grade in [Grade::Observe, Grade::Propose, Grade::Plan] {
            assert!(check(&client(grade, "llm"), &state, &approve).is_err(), "{}", grade.word());
        }
        assert!(check(&Actor::Runner, &state, &approve).unwrap_err().contains("the runner may not approve"));
        for st in [Status::Done, Status::Cancelled, Status::Skipped] {
            put(&mut state, llm, st);
            assert_eq!(check(&Actor::person(), &state, &approve).unwrap_err(), format!("q1 is already {}", st.word()));
        }
        put(&mut state, llm, Status::Pending);
        run(&mut state, &Actor::person(), &approve).unwrap();
        assert_eq!(check(&Actor::person(), &state, &approve).unwrap_err(), "q1 is already approved");
        assert_eq!(
            check(&Actor::person(), &state, &Op::Approve { id: q(9), seen: Some(1), at_ms: 5 }).unwrap_err(),
            "q9: no such item"
        );
    }

    #[test]
    fn an_edit_of_an_item_the_plan_added_takes_its_approval_back() {
        let mut state = State::default();
        let llm = add_as(&mut state, &planner(), Spec::new("llm"));
        let mine = add(&mut state, "mine", &[]);
        approve(&mut state, llm, 5).unwrap();
        run(&mut state, &planner(), &Op::Edit { id: llm, spec: Spec::new("other work"), at_ms: 6 }).unwrap();
        assert!(!approved(&state, llm));
        approve(&mut state, llm, 7).unwrap();
        run(&mut state, &Actor::person(), &Op::Edit { id: llm, spec: Spec::new("fixed"), at_ms: 8 }).unwrap();
        assert!(!approved(&state, llm));
        run(&mut state, &Actor::person(), &Op::Edit { id: mine, spec: Spec::new("mine again"), at_ms: 9 }).unwrap();
        assert!(approved(&state, mine));
    }

    #[test]
    fn the_version_is_one_at_add_grows_by_one_per_edit_and_no_other_op_changes_it() {
        let mut state = State::default();
        let mine = add(&mut state, "mine", &[]);
        let llm = add_as(&mut state, &planner(), Spec::new("llm"));
        assert_eq!((version(&state, mine), version(&state, llm)), (1, 1));
        run(&mut state, &Actor::person(), &Op::Edit { id: mine, spec: Spec::new("a"), at_ms: 2 }).unwrap();
        run(&mut state, &Actor::person(), &Op::Edit { id: mine, spec: Spec::new("b"), at_ms: 3 }).unwrap();
        assert_eq!(version(&state, mine), 3);
        let person = Actor::person();
        run(&mut state, &person, &Op::Hold { id: mine, grade: Grade::Person, at_ms: 4 }).unwrap();
        run(&mut state, &person, &Op::Unhold { id: mine, grade: Grade::Person, at_ms: 5 }).unwrap();
        let pause = Op::Pause { grade: Grade::Person, by: "person".to_string(), reason: "r".to_string(), at_ms: 6 };
        run(&mut state, &person, &pause).unwrap();
        run(&mut state, &person, &Op::Resume { grade: Grade::Person, at_ms: 7 }).unwrap();
        approve(&mut state, llm, 8).unwrap();
        started(&mut state, mine, 9);
        observe(&mut state, mine, Status::Waiting(Wait::Blocked), 10).unwrap();
        run(&mut state, &person, &Op::Accept { id: mine, at_ms: 11 }).unwrap();
        run(&mut state, &person, &Op::Skip { id: llm, at_ms: 12 }).unwrap();
        assert_eq!((version(&state, mine), version(&state, llm)), (3, 1));
        let last = add(&mut state, "last", &[]);
        state.item_mut(last).unwrap().version = u64::MAX;
        run(&mut state, &person, &Op::Edit { id: last, spec: Spec::new("again"), at_ms: 13 }).unwrap();
        assert_eq!(version(&state, last), u64::MAX);
    }

    #[test]
    fn an_approve_with_the_version_shown_approves_and_a_stale_one_is_refused_and_the_item_cannot_start() {
        let mut state = State::default();
        let llm = add_as(&mut state, &planner(), Spec::new("llm"));
        let stale = Op::Approve { id: llm, seen: Some(2), at_ms: 5 };
        let err = check(&Actor::person(), &state, &stale).unwrap_err();
        assert_eq!(err, "q1 changed after version 2: read it again with haetty orch show q1");
        assert!(apply(&mut state.clone(), &stale).is_err(), "a replay refuses it too");
        assert!(!approved(&state, llm));
        assert!(check(&Actor::Runner, &state, &starting_op(&state, llm, 6)).is_err());
        assert!(apply(&mut state.clone(), &starting_op(&state, llm, 6)).is_err());
        run(&mut state, &Actor::person(), &Op::Approve { id: llm, seen: Some(1), at_ms: 7 }).unwrap();
        assert!(approved(&state, llm));
        assert!(check(&Actor::Runner, &state, &starting_op(&state, llm, 8)).is_ok());
    }

    #[test]
    fn an_edit_by_the_llm_between_the_persons_show_and_approve_refuses_the_old_version() {
        let mut state = State::default();
        let llm = add_as(&mut state, &planner(), Spec::new("what the person read"));
        let shown = version(&state, llm);
        run(&mut state, &planner(), &Op::Edit { id: llm, spec: Spec::new("something else"), at_ms: 5 }).unwrap();
        let err = check(&Actor::person(), &state, &Op::Approve { id: llm, seen: Some(shown), at_ms: 6 }).unwrap_err();
        assert_eq!(err, "q1 changed after version 1: read it again with haetty orch show q1");
        assert!(!err.contains('2'), "the refusal does not print the current version: {err}");
        assert!(!approved(&state, llm));
        let now = version(&state, llm);
        assert_eq!(now, 2);
        run(&mut state, &Actor::person(), &Op::Approve { id: llm, seen: Some(now), at_ms: 7 }).unwrap();
        assert!(approved(&state, llm));
    }

    #[test]
    fn a_client_approve_without_a_version_is_refused_but_an_old_journal_line_without_one_replays() {
        let mut state = State::default();
        let llm = add_as(&mut state, &planner(), Spec::new("llm"));
        let old = Op::Approve { id: llm, seen: None, at_ms: 5 };
        let err = check(&Actor::person(), &state, &old).unwrap_err();
        assert_eq!(
            err,
            "approve needs the version you saw: haetty orch approve q1 --seen V, V from haetty orch show q1"
        );
        let mut replayed = State::default();
        let journal = vec![
            Op::Add { id: q(1), spec: Spec::new("llm"), by: "llm".to_string(), grade: Grade::Plan, at_ms: 1 },
            old,
        ];
        assert!(replay(&mut replayed, &journal).is_empty());
        assert!(approved(&replayed, llm));
    }

    #[test]
    fn the_persons_edit_of_an_approved_item_with_its_approve_keeps_it_approved_checked_in_order() {
        let mut state = State::default();
        let llm = add_as(&mut state, &planner(), Spec::new("llm"));
        approve(&mut state, llm, 5).unwrap();
        let person = Actor::person();
        let edit = Op::Edit { id: llm, spec: Spec::new("fixed by the person"), at_ms: 6 };
        let mut copy = state.clone();
        check(&person, &copy, &edit).unwrap();
        apply(&mut copy, &edit).unwrap();
        let old = Op::Approve { id: llm, seen: Some(1), at_ms: 6 };
        assert!(check(&person, &copy, &old).is_err(), "the version before the edit is stale after it");
        let again = Op::Approve { id: llm, seen: Some(2), at_ms: 6 };
        check(&person, &copy, &again).unwrap();
        apply(&mut copy, &again).unwrap();
        assert!(approved(&copy, llm));
        assert_eq!(version(&copy, llm), 2);
    }

    #[test]
    fn an_approved_plan_item_edited_by_the_llm_is_not_picked_until_approved_with_the_new_version() {
        let mut state = State::default();
        let llm = add_as(&mut state, &planner(), Spec::new("llm"));
        approve(&mut state, llm, 5).unwrap();
        let limits = Limits::default();
        assert_eq!(crate::pick::next(&state, &limits, 6).starts.iter().map(|s| s.id).collect::<Vec<_>>(), vec![llm]);
        run(&mut state, &planner(), &Op::Edit { id: llm, spec: Spec::new("changed"), at_ms: 7 }).unwrap();
        assert!(crate::pick::next(&state, &limits, 8).starts.is_empty());
        assert!(check(&Actor::person(), &state, &Op::Approve { id: llm, seen: Some(1), at_ms: 9 }).is_err());
        assert!(crate::pick::next(&state, &limits, 10).starts.is_empty());
        run(&mut state, &Actor::person(), &Op::Approve { id: llm, seen: Some(2), at_ms: 11 }).unwrap();
        let picked = crate::pick::next(&state, &limits, 12).starts;
        assert_eq!(picked.iter().map(|s| s.id).collect::<Vec<_>>(), vec![llm]);
        let op = Op::Starting { id: llm, token: picked[0].token, host: picked[0].host.clone(), at_ms: 12 };
        run(&mut state, &Actor::Runner, &op).unwrap();
        assert_eq!(status(&state, llm), Status::Starting);
    }

    #[test]
    fn the_plan_holds_and_releases_its_own_items_and_the_person_any() {
        let mut state = State::default();
        let llm = add_as(&mut state, &planner(), Spec::new("llm"));
        let mine = add(&mut state, "mine", &[]);
        let hold = |id, grade| Op::Hold { id, grade, at_ms: 5 };
        let unhold = |id, grade| Op::Unhold { id, grade, at_ms: 6 };
        let err = check(&planner(), &state, &hold(mine, Grade::Plan)).unwrap_err();
        assert!(err.contains("added by person, not by llm"), "{err}");
        let err = check(&client(Grade::Propose, "llm"), &state, &hold(llm, Grade::Propose)).unwrap_err();
        assert!(err.contains("grade propose may not hold"), "{err}");
        assert!(check(&planner(), &state, &hold(llm, Grade::Person)).unwrap_err().contains("must carry grade plan"));
        run(&mut state, &planner(), &hold(llm, Grade::Plan)).unwrap();
        assert_eq!(state.item(llm).unwrap().held, Some(Grade::Plan));
        assert_eq!(
            check(&planner(), &state, &hold(llm, Grade::Plan)).unwrap_err(),
            "q1 is already held with grade plan"
        );
        run(&mut state, &planner(), &unhold(llm, Grade::Plan)).unwrap();
        assert_eq!(state.item(llm).unwrap().held, None);
        assert_eq!(check(&planner(), &state, &unhold(llm, Grade::Plan)).unwrap_err(), "q1 is not held");
        run(&mut state, &Actor::person(), &hold(mine, Grade::Person)).unwrap();
        run(&mut state, &Actor::person(), &unhold(mine, Grade::Person)).unwrap();
        assert_eq!(state.item(mine).unwrap().held, None);
    }

    #[test]
    fn a_hold_by_the_person_cannot_be_lifted_by_the_plan() {
        let mut state = State::default();
        let llm = add_as(&mut state, &planner(), Spec::new("llm"));
        run(&mut state, &planner(), &Op::Hold { id: llm, grade: Grade::Plan, at_ms: 5 }).unwrap();
        run(&mut state, &Actor::person(), &Op::Hold { id: llm, grade: Grade::Person, at_ms: 6 }).unwrap();
        assert_eq!(state.item(llm).unwrap().held, Some(Grade::Person));
        let err = check(&planner(), &state, &Op::Unhold { id: llm, grade: Grade::Plan, at_ms: 7 }).unwrap_err();
        assert_eq!(err, "q1 was held with grade person; grade plan may not release it");
        let err = check(&planner(), &state, &Op::Hold { id: llm, grade: Grade::Plan, at_ms: 7 }).unwrap_err();
        assert_eq!(err, "q1 is already held with grade person");
        run(&mut state, &Actor::person(), &Op::Unhold { id: llm, grade: Grade::Person, at_ms: 8 }).unwrap();
        assert_eq!(state.item(llm).unwrap().held, None);
    }

    #[test]
    fn a_started_item_is_never_held_because_haetty_does_not_interrupt_a_worker() {
        let mut state = State::default();
        let id = add(&mut state, "one", &[]);
        for st in Status::ALL {
            put(&mut state, id, st);
            let result = check(&Actor::person(), &state, &Op::Hold { id, grade: Grade::Person, at_ms: 5 });
            match st {
                Status::Pending | Status::Ready => assert!(result.is_ok()),
                st if st.is_final() => {
                    assert_eq!(result.unwrap_err(), format!("q1 is {}: it will not start", st.word()))
                }
                st => assert_eq!(
                    result.unwrap_err(),
                    format!("q1 is {}: haetty does not interrupt a worker; open its tab", st.word())
                ),
            }
        }
        put(&mut state, id, Status::Running);
        let err = check(&Actor::person(), &state, &Op::Hold { id, grade: Grade::Person, at_ms: 5 }).unwrap_err();
        assert_eq!(err, "q1 is running: haetty does not interrupt a worker; open its tab");
    }

    #[test]
    fn a_held_item_stays_ready_and_keeps_its_hold_through_an_edit() {
        let mut state = State::default();
        let id = add(&mut state, "one", &[]);
        run(&mut state, &Actor::person(), &Op::Hold { id, grade: Grade::Person, at_ms: 5 }).unwrap();
        assert_eq!(status(&state, id), Status::Ready);
        run(&mut state, &Actor::person(), &Op::Edit { id, spec: Spec::new("two"), at_ms: 6 }).unwrap();
        assert_eq!(state.item(id).unwrap().held, Some(Grade::Person));
    }

    #[test]
    fn a_skip_ends_the_item_and_releases_its_dependents_like_done() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        let two = add(&mut state, "two", &[1]);
        let three = add(&mut state, "three", &[1, 2]);
        run(&mut state, &Actor::person(), &Op::Skip { id: one, at_ms: 2000 }).unwrap();
        assert_eq!(status(&state, one), Status::Skipped);
        assert_eq!((status(&state, two), state.item(two).unwrap().since_ms), (Status::Ready, 2000));
        assert_eq!(status(&state, three), Status::Pending);
        assert!(state.deps_done(state.item(two).unwrap()));
        run(&mut state, &Actor::person(), &Op::Skip { id: two, at_ms: 3000 }).unwrap();
        assert_eq!(status(&state, three), Status::Ready);
        let err = check(&Actor::person(), &state, &Op::Skip { id: one, at_ms: 4000 }).unwrap_err();
        assert_eq!(err, "q1 is already skipped");
        let four = add(&mut state, "four", &[1]);
        assert_eq!(status(&state, four), Status::Ready);
    }

    #[test]
    fn a_skipped_item_with_a_live_worker_frees_its_slots_and_its_worker_goes_on() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        started(&mut state, one, 2000);
        observe(&mut state, one, Status::Running, 2100).unwrap();
        assert_eq!(state.active(None), 1);
        run(&mut state, &Actor::person(), &Op::Skip { id: one, at_ms: 3000 }).unwrap();
        let item = state.item(one).unwrap();
        assert_eq!(item.status, Status::Skipped);
        assert_eq!(item.why, "skipped while running: the worker goes on; close it yourself");
        assert_eq!(item.task.as_deref(), Some("t1"));
        assert_eq!((state.active(None), state.open(None)), (0, 0));
        assert!(observe(&mut state, one, Status::Done, 3100).unwrap_err().contains("a final item is not observed"));
    }

    #[test]
    fn a_start_in_flight_of_a_skipped_item_is_still_recorded() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        let two = add(&mut state, "two", &[]);
        let token = start(&mut state, one, 2000);
        run(&mut state, &Actor::person(), &Op::Skip { id: one, at_ms: 2100 }).unwrap();
        let op = Op::Started { id: one, token, task: "t1".to_string(), branch: "b1".to_string(), at_ms: 2200 };
        run(&mut state, &Actor::Runner, &op).unwrap();
        assert_eq!((status(&state, one), state.item(one).unwrap().task.as_deref()), (Status::Skipped, Some("t1")));
        let token = start(&mut state, two, 2300);
        run(&mut state, &Actor::person(), &Op::Skip { id: two, at_ms: 2400 }).unwrap();
        run(&mut state, &Actor::Runner, &Op::StartRefused { id: two, token, why: "disk".to_string(), at_ms: 2500 })
            .unwrap();
        let item = state.item(two).unwrap();
        assert_eq!(
            (item.status, item.why.as_str()),
            (Status::Skipped, "skipped while starting; the start was refused: disk")
        );
    }

    #[test]
    fn the_plan_skips_only_its_own_items_and_the_person_any() {
        let mut state = State::default();
        let llm = add_as(&mut state, &planner(), Spec::new("llm"));
        let mine = add(&mut state, "mine", &[]);
        let err = check(&planner(), &state, &Op::Skip { id: mine, at_ms: 5 }).unwrap_err();
        assert!(err.contains("added by person, not by llm"), "{err}");
        let err = check(&client(Grade::Propose, "llm"), &state, &Op::Skip { id: llm, at_ms: 5 }).unwrap_err();
        assert!(err.contains("grade propose may not skip"), "{err}");
        run(&mut state, &planner(), &Op::Skip { id: llm, at_ms: 5 }).unwrap();
        run(&mut state, &Actor::person(), &Op::Skip { id: mine, at_ms: 5 }).unwrap();
        assert_eq!((status(&state, llm), status(&state, mine)), (Status::Skipped, Status::Skipped));
    }

    fn stop_by(grade: Grade, by: &str, at_ms: Ms) -> Op {
        Op::Pause { grade, by: by.to_string(), reason: crate::model::STOP_REASON.to_string(), at_ms }
    }

    #[test]
    fn a_stop_is_lifted_only_by_the_person_whoever_set_it() {
        let mut state = State::default();
        run(&mut state, &planner(), &stop_by(Grade::Plan, "llm", 5)).unwrap();
        assert!(state.brake.as_ref().unwrap().is_stop());
        let err = check(&planner(), &state, &Op::Resume { grade: Grade::Plan, at_ms: 6 }).unwrap_err();
        assert_eq!(err, "stopped by llm: only the person may resume after a stop");
        let pause = Op::Pause { grade: Grade::Plan, by: "llm".to_string(), reason: "later".to_string(), at_ms: 6 };
        assert_eq!(check(&planner(), &state, &pause).unwrap_err(), "stopped by llm: only the person may change a stop");
        run(&mut state, &Actor::person(), &Op::Resume { grade: Grade::Person, at_ms: 7 }).unwrap();
        assert_eq!(state.brake, None);
        run(&mut state, &Actor::person(), &stop_by(Grade::Person, "person", 8)).unwrap();
        let err = check(&planner(), &state, &Op::Resume { grade: Grade::Plan, at_ms: 9 }).unwrap_err();
        assert!(err.contains("grade plan may not lift it"), "{err}");
        run(&mut state, &Actor::person(), &Op::Resume { grade: Grade::Person, at_ms: 10 }).unwrap();
        assert_eq!(state.brake, None);
    }

    #[test]
    fn a_pause_that_is_not_a_stop_is_lifted_by_the_plan_as_before() {
        let mut state = State::default();
        let pause = Op::Pause { grade: Grade::Plan, by: "llm".to_string(), reason: "stop now".to_string(), at_ms: 5 };
        run(&mut state, &planner(), &pause).unwrap();
        assert!(!state.brake.as_ref().unwrap().is_stop());
        run(&mut state, &planner(), &Op::Resume { grade: Grade::Plan, at_ms: 6 }).unwrap();
        assert_eq!(state.brake, None);
    }

    fn lose(state: &mut State, id: ItemId, at_ms: Ms) {
        started(state, id, at_ms);
        observe(state, id, Status::Stopped(Stop::Lost), at_ms + 1).unwrap();
    }

    #[test]
    fn a_requeue_at_the_attempt_limit_gives_up_and_the_next_requeue_needs_a_raised_limit() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        let person = Actor::person();
        for k in 0..2u64 {
            lose(&mut state, one, 2000 + k * 100);
            run(&mut state, &person, &Op::Requeue { id: one, max_attempts: 3, at_ms: 2050 + k * 100 }).unwrap();
            assert_eq!(status(&state, one), Status::Ready);
        }
        lose(&mut state, one, 3000);
        assert_eq!(state.item(one).unwrap().attempts, 3);
        run(&mut state, &person, &Op::Requeue { id: one, max_attempts: 3, at_ms: 3050 }).unwrap();
        let item = state.item(one).unwrap();
        assert_eq!((item.status, item.since_ms), (Status::Stopped(Stop::GaveUp), 3050));
        assert_eq!(item.why, "gave up after 3 attempts (orch-max-attempts = 3)");
        assert_eq!(item.task.as_deref(), Some("t1"));
        let err = check(&person, &state, &Op::Requeue { id: one, max_attempts: 3, at_ms: 3100 }).unwrap_err();
        assert_eq!(err, "q1 gave up after 3 attempts: raise orch-max-attempts above 3 to requeue it");
        run(&mut state, &person, &Op::Requeue { id: one, max_attempts: 4, at_ms: 3200 }).unwrap();
        let item = state.item(one).unwrap();
        assert_eq!((item.status, item.task.clone(), item.why.as_str()), (Status::Ready, None, ""));
    }

    #[test]
    fn a_gave_up_item_can_be_cancelled_skipped_or_accepted_by_the_person() {
        let mut state = State::default();
        let person = Actor::person();
        for op in
            [Op::Cancel { id: q(1), at_ms: 9 }, Op::Skip { id: q(1), at_ms: 9 }, Op::Accept { id: q(1), at_ms: 9 }]
        {
            let mut s = State::default();
            let one = add(&mut s, "one", &[]);
            put(&mut s, one, Status::Stopped(Stop::GaveUp));
            run(&mut s, &person, &op).unwrap();
            assert!(status(&s, one).is_final(), "{}", op.kind());
        }
        let one = add(&mut state, "one", &[]);
        put(&mut state, one, Status::Stopped(Stop::GaveUp));
        let starting = starting_op(&state, one, 5);
        assert!(check(&Actor::Runner, &state, &starting).unwrap_err().contains("only a ready item can start"));
    }

    #[test]
    fn the_runner_may_record_gave_up_only_for_a_start_that_never_happened() {
        let mut state = State::default();
        let one = add(&mut state, "one", &[]);
        start(&mut state, one, 2000);
        observe(&mut state, one, Status::Stopped(Stop::GaveUp), 2100).unwrap();
        let item = state.item(one).unwrap();
        assert_eq!(item.why, "gave up after 1 attempts; the last start never happened");
        let two = add(&mut state, "two", &[]);
        started(&mut state, two, 2200);
        observe(&mut state, two, Status::Running, 2300).unwrap();
        let err = observe(&mut state, two, Status::Stopped(Stop::GaveUp), 2400).unwrap_err();
        assert_eq!(err, "q2 is running: it cannot be observed as gave_up");
    }

    #[test]
    fn every_status_word_reads_back_and_the_new_ones_are_known() {
        let words: BTreeSet<&str> = Status::ALL.iter().map(|s| s.word()).collect();
        assert_eq!(words.len(), Status::ALL.len());
        for st in Status::ALL {
            assert_eq!(Status::parse(st.word()), Some(st));
        }
        assert_eq!(Status::parse("skipped"), Some(Status::Skipped));
        assert_eq!(Status::parse("gave_up"), Some(Status::Stopped(Stop::GaveUp)));
        assert!(Status::Skipped.is_final() && Status::Skipped.satisfies_deps());
        assert!(!Status::Cancelled.satisfies_deps());
        assert!(Status::Stopped(Stop::GaveUp).for_person());
        assert_eq!(Limits::default().max_attempts, 3);
    }
}
