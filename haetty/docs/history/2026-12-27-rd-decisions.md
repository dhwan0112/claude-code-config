# 2026-12-27: the person's decisions on design 22 (now design 28) (waiting items 62–65) and the order of RD

Design: [design/28](../design/28-remote-desktops.md) §28.9. RD0's record: [2026-12-26-rd0.md](2026-12-26-rd0.md).
Given in the person's conversation that starts RD1 (2026-12-27), in Korean; registered here in English, meaning
unchanged.

## The person's words

- 62: "(b) kramers와 pauli의 haetty daemon이 화면을 직접 잡아 지금의 tailnet·bridge 연결로 보냅니다. RDP·VNC
  클라이언트와 비밀번호는 없습니다." (b): the haetty daemons on kramers and pauli capture the screen themselves and
  send it over today's tailnet and bridge links; no RDP or VNC client and no password.
- 63: "화면 전송용 세션 종류와 메시지를 추가하고, 병합할 때 비어 있는 다음 프로토콜 번호를 씁니다." A session
  kind and messages for sending the screen are added; the merge takes the next free protocol number.
- 64: "kramers의 Wayland 화면 공유 동의는 처음 한 번만 받고, restore token을 haetty 상태 폴더에 저장합니다. 동의
  창은 사용자가 직접 누릅니다." The Wayland screen-sharing consent on kramers is asked only the first time; the
  restore token is kept in haetty's state directory; the person clicks the consent dialog themself.
- 65: "바뀐 타일은 무손실, 스크롤과 창 이동은 copy-rectangle, 움직이는 부분은 JPEG. H.264는 넣지 않습니다."
  Changed tiles lossless, scrolls and moved windows as copy-rectangle, moving parts as JPEG; no H.264.
- Order: "원격 데스크톱이 다른 단계보다 먼저이고 무거운 검사 자리도 먼저 씁니다. 도는 검사는 끊지 말고 다음
  빈자리를 받으세요." Remote desktops come before the other stages and take the heavy-check slots first; a check that
  is running is not interrupted, RD takes the next free slot.

## What each answer fixes

| Item | Decided |
|---|---|
| 62 | way (b) of §28.4: capture in the daemon of the machine shown, sent over the existing link; no RDP/VNC client, no password, no credential of any desktop server |
| 63 | a new session kind and its messages; the protocol number is the next free one at the merge into `main` (34 on `main` at `ee808c5`, so 35 unless another merge takes it first) |
| 64 | `persist_mode = 2`; the restore token in the instance's state directory; the portal's dialog is answered only by the person's click on kramers |
| 65 | lossless lz4 tiles of 64 px, a copy-rectangle message, JPEG for tiles that keep changing; no H.264, no OpenH264 |
| order | RD before the other stages (HANDOFF's order changes accordingly), first claim on `tools/heavy.sh` slots without stopping a running check |

## The scope the person gave RD1 (2026-12-27)

design/28 §28.6 as written: X11 capture (pauli) and Wayland capture (kramers), the transport, drawing in a tab and in a
split pane on Windows and Linux, opened from the Hosts screen. No input of any kind. Nothing is sent to an Observe
connection. Nothing opens on an event.

Steps, in the person's order: (1) the riskiest first, the Wayland screen cast from the daemon, stopping just before the
consent dialog and saying so in one line; X11, the transport and the drawing go on meanwhile; (2) a test from the
daemon to the window with recorded frames or a fake X server, latency from a stamp in the frame; (3) the new screen's
DESIGN §2 sentences and frames (three themes, IBM Plex) shown to the person first and registered as reference frames
only after approval; (4) RD2's design written beside it (the RemoteDesktop portal and XTEST, which role may send input
when and how it is turned off, the protected areas that change); no input code before the person approves it; (5) the
commands for a dev build on KDH02 and for updating pauli's haetty (0.4.1 today), run by the person.

Testing: per commit only the related tests; the full window tests once just before the merge into `main`; no re-check
for a documents-only commit; no 1-hour soak. Push to the branch; the merge into `main` only after the person's
approval.

## What the answers do not approve

RD1's DESIGN §2 sentences and reference frames (step 3), any protected-area change (the IPC role checks in
`crates/haetty-daemon/src/roles.rs` among them, until the approval below), RD2's input rules and code, installing or
changing anything on kramers or pauli, and the merge into `main`.

## Approved later the same day: the role check for the desktop messages (protected area)

Asked: `roles.rs` needs two allow arms (`DesktopOpen`, `DesktopNext`, `DesktopClose` true for `Role::Control`, false
for every other role) and three arms in `Daemon::message` that hand those messages to the desktop module; without the
dispatch arms an allowed message falls into `input` and is dropped. The person's answer:

- "crates/haetty-daemon/src/roles.rs 수정을 승인합니다. 범위는 원격 화면을 열고 받고 닫는 메시지(DesktopOpen,
  DesktopNext, DesktopClose)를 Control 권한에만 허용하는 줄이고, 보기 권한 연결은 계속 막습니다. 이 범위로 RD1에
  커밋하고 보호 영역 승인 사실을 커밋 메시지와 결정 기록에 남겨 주세요. roles.rs의 다른 변경, 입력(RD2) 코드, 새
  화면 그림, main 병합은 이 승인에 들어 있지 않습니다." The change to `roles.rs` is approved. Its scope is the lines
  that allow the messages that open, receive and close a remote screen (`DesktopOpen`, `DesktopNext`, `DesktopClose`)
  to the Control role only; View connections stay refused. Commit it to RD1 in that scope and record the approval in
  the commit message and the decision record. Other changes to `roles.rs`, input (RD2) code, the new screen's
  pictures and the merge into `main` are not part of this approval.

| Approved | Not approved |
|---|---|
| the two allow arms (Control true, every other role false) and the three dispatch arms that were asked about, in one commit of their own on `haetty/rd1` with the phrase "protected area, approved" | any other line of `roles.rs`; View (or Observe, Report, Task) receiving or opening desktops; RD2 input messages and code; the RD1 screen's DESIGN §2 sentences and reference frames; the merge into `main` |

Committed as `08608deb` ("protected area, approved" with the person's words): `roles.rs` changes exactly these
lines and no other. The commit also holds the daemon's desktop code that the dispatch arms call, because that code
cannot build or pass clippy without them (it would be dead code); its message says so.
