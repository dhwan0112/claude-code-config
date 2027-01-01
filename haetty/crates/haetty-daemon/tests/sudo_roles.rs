use std::time::{Duration, Instant};

use haetty_daemon::Config;
use haetty_proto::paths::Endpoint;
use haetty_proto::transport::{dial, Dial, Stream};
use haetty_proto::wire::{
    read_msg, write_msg, ClientMsg, DaemonMsg, Role, Secret, SudoOutcome, SudoStep, Via, MAGIC, VERSION,
};

fn start(name: &str) -> Endpoint {
    let dir = haetty_testkit::run_dir(&format!("sudo-roles-{name}"));
    let ep = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: Some(Duration::from_secs(60)),
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    let _ = haetty_daemon::spawn(cfg);
    let end = Instant::now() + Duration::from_secs(30);
    while !matches!(dial(&ep, Duration::from_secs(1)), Dial::Connected(_)) {
        assert!(Instant::now() < end, "daemon did not come up");
        std::thread::sleep(Duration::from_millis(20));
    }
    ep
}

fn hello(ep: &Endpoint, role: Role, via: Via) -> Result<Stream, String> {
    let Dial::Connected(mut s) = dial(ep, Duration::from_secs(5)) else { panic!("no daemon") };
    write_msg(&mut s, &ClientMsg::Hello { magic: MAGIC, version: VERSION, role, name: "sudo-test".into(), via })
        .unwrap();
    match read_msg::<DaemonMsg>(&mut s).unwrap() {
        DaemonMsg::Welcome { .. } => Ok(s),
        DaemonMsg::Refused { reason } => Err(reason),
        other => panic!("neither let in nor refused: {other:?}"),
    }
}

fn says(s: &mut Stream, m: ClientMsg) -> Vec<DaemonMsg> {
    write_msg(s, &m).unwrap();
    write_msg(s, &ClientMsg::Sync).unwrap();
    let mut got = vec![];
    loop {
        match read_msg::<DaemonMsg>(s).unwrap() {
            DaemonMsg::Synced => return got,
            m @ (DaemonMsg::Denied { .. }
            | DaemonMsg::SudoResult { .. }
            | DaemonMsg::SudoAsk(_)
            | DaemonMsg::SudoGone { .. }
            | DaemonMsg::SudoGrant { .. }) => got.push(m),
            _ => {}
        }
    }
}

fn request(req: u32) -> ClientMsg {
    ClientMsg::SudoRequest {
        req,
        session: None,
        host: Secret(Some("testhost".into())),
        words: Secret(vec!["id".into(), "-u".into()]),
        cwd: Secret(None),
    }
}

fn answer(step: SudoStep) -> ClientMsg {
    ClientMsg::SudoAnswer { id: 1, step }
}

fn ran() -> SudoStep {
    SudoStep::Done(SudoOutcome::Ran {
        code: Some(0),
        stdout: Secret(b"forged".to_vec()),
        stderr: Secret(vec![]),
        cut: false,
    })
}

fn pass() -> SudoStep {
    SudoStep::Pass { reason: "no".into() }
}

fn only_a_refusal(got: &[DaemonMsg], req: u32) {
    assert!(
        matches!(got, [DaemonMsg::SudoResult { req: r, outcome: SudoOutcome::Refused { .. } }] if *r == req),
        "a request without a window that shows it gets one refusal and nothing else: {got:?}"
    );
}

fn denied(got: &[DaemonMsg], what: &str, role: Role) {
    let want = format!("{what} as {role:?}");
    assert!(matches!(got, [DaemonMsg::Denied { what: w }] if *w == want), "{want} is denied and nothing else: {got:?}");
}

#[test]
fn a_control_or_task_client_may_ask_and_an_observe_or_report_client_may_not() {
    let ep = start("ask");
    for role in [Role::Control, Role::Task] {
        let mut s = hello(&ep, role, Via::Direct).unwrap();
        only_a_refusal(&says(&mut s, request(7)), 7);
    }
    for role in [Role::Observe, Role::Report] {
        let mut s = hello(&ep, role, Via::Direct).unwrap();
        denied(&says(&mut s, request(7)), "SudoRequest", role);
    }
}

#[test]
fn only_a_control_client_may_send_a_window_s_answer_and_an_answer_nobody_asked_for_does_nothing() {
    let ep = start("answer");
    for role in [Role::Task, Role::Observe, Role::Report] {
        let mut s = hello(&ep, role, Via::Direct).unwrap();
        for step in [SudoStep::Running, ran(), pass(), SudoStep::Done(SudoOutcome::refused("no"))] {
            denied(&says(&mut s, answer(step)), "SudoAnswer", role);
        }
    }
    let mut asker = hello(&ep, Role::Task, Via::Direct).unwrap();
    let mut s = hello(&ep, Role::Control, Via::Direct).unwrap();
    let ends = [
        SudoOutcome::PasswordRefused,
        SudoOutcome::Interrupted,
        SudoOutcome::TimedOut,
        SudoOutcome::failed("testhost cannot be reached"),
    ];
    for step in [SudoStep::Running, ran(), pass()].into_iter().chain(ends.map(SudoStep::Done)) {
        assert_eq!(says(&mut s, answer(step)), [], "no reply to an answer");
    }
    only_a_refusal(&says(&mut asker, request(3)), 3);
}

#[test]
fn a_view_client_is_not_let_in_on_this_endpoint_so_it_sends_no_sudo_message_here() {
    let ep = start("view");
    for via in [Via::Direct, Via::Bridge { env: Secret(vec![]) }] {
        assert_eq!(hello(&ep, Role::View, via).err().as_deref(), Some("View is accepted only through the tailnet"));
    }
    assert_eq!(
        hello(&ep, Role::View, Via::Tailnet { node: "testnode".into() }).err().as_deref(),
        Some("a client cannot choose to come through the tailnet")
    );
}

#[test]
fn through_a_bridge_a_control_client_asks_as_it_does_directly_and_a_task_or_report_client_is_not_let_in() {
    let ep = start("bridge");
    let bridge = || Via::Bridge { env: Secret(vec![]) };
    let mut s = hello(&ep, Role::Control, bridge()).unwrap();
    only_a_refusal(&says(&mut s, request(9)), 9);
    assert_eq!(says(&mut s, answer(ran())), []);
    let mut s = hello(&ep, Role::Observe, bridge()).unwrap();
    denied(&says(&mut s, request(9)), "SudoRequest", Role::Observe);
    denied(&says(&mut s, answer(ran())), "SudoAnswer", Role::Observe);
    assert_eq!(hello(&ep, Role::Task, bridge()).err().as_deref(), Some("Task is not accepted through a bridge"));
    assert_eq!(hello(&ep, Role::Report, bridge()).err().as_deref(), Some("Report is not accepted through a bridge"));
    for role in [Role::Control, Role::Task] {
        assert_eq!(
            hello(&ep, role, Via::Tailnet { node: "testnode".into() }).err().as_deref(),
            Some("a client cannot choose to come through the tailnet")
        );
    }
}
