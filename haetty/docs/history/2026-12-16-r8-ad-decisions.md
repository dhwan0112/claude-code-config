# Decisions for R8 and AD (2026-12-16)

Found while preparing the two stages: three points of R8 and one of AD that the approvals of 2026-12-14 (R8-1…3,
AD-1) do not name. They were items 5 and 6 of `docs/waiting-for-person.md`.

## The person's decision (2026-12-16, verbatim)

> docs/waiting-for-person.md 5번(R8)과 6번(AD)은 적어 둔 권장안대로 정합니다. 5번: 중계 등록용 IPC 메시지 1개를
> R8-1에 포함, 질문 중인 세션에는 원격 메시지도 보류(0바이트 기록), 받는 쪽 설정에 없는 보내는 기기 이름은 off로
> 처리하고 문서에 명시. 6번: 새 IPC 없이 후보마다 ssh -oBatchMode=yes HOST haetty fleet --json --self 한 번. 결정
> 기록에 남겨 주세요. install-stable.sh 표기 수정 3건은 이 결정에 포함되지 않습니다.

## What it settles

- **R8, a relay registration message.** One more IPC message is part of R8-1: the window tells the local daemon that
  it holds the link to a host, so the command line's `send` and `ask` can be refused at once when no window does.
- **R8, an asking session.** A remote message to a session that asks is held as a local one is: queued, 0 bytes
  written while it asks. It is not refused.
- **R8, the sender's machine name.** The relaying window declares its name. A name the receiver's config does not
  list counts as `messages = off`. The docs say that the name is no stronger than the ssh login.
- **AD, the load.** No new IPC: one `ssh -oBatchMode=yes HOST haetty fleet --json --self` per candidate.
- **Not part of this decision:** the three shellcheck findings in `tools/install-stable.sh` (a protected area).

## Also decided that day

The person allowed heavy builds and e2e runs on pauli while kramers runs the candidate check. The gate, the commit
order (FL, SC, then R8 and AD) and merges to `main` stay on kramers.

## Second decision the same day (items 8 and 9 of the waiting file)

Found in the reviews of AD and R8: the Fleet screen's "not now" mark is in design/16 §16.4 but not in AD-1's wording,
and R8's build needed two IPC messages beyond the one registration message.

### The person's decision (2026-12-16, verbatim)

> The recommendations for waiting-for-person items 8 and 9 are approved as written. Item 8: include the "not now"
> indicator on the Fleet screen in AD-1. Item 9: include the two IPC messages, Outgoing and RelayResult, in R8-1.
> Record both decisions and go ahead with the R8 protected-area commit, keeping the existing order: after the 7th
> check, then FL → SC → R8·AD through GATE.

### What it settles

- **AD-1** also covers the mark on the Fleet screen: one dim text after the host's heading
  (`pauli: not now (a worker did not start: t7)`), existing grey, with its reference frame.
- **R8-1** also covers `DaemonMsg::Outgoing` (the daemon hands an outgoing message to the registered relay) and
  `RelayResult` (the relay reports what the other machine said). R8's protected commit can be made.
- Accepted with item 9 as written: the hourly limit is per declared machine name with no limit over all machines,
  and a worker started with `--host` begins at chain depth 0.
- The order stays: the seventh candidate check, then FL, SC, R8 and AD, each through the gate.
