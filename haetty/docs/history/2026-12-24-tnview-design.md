# 2026-12-24: design 20, other devices' sessions over the tailnet, panes, several windows (design only)

Branch `windows/2026-12-24-tnview` from `main` `eba098c`, on kramers, beside another kramers session that builds
fetch and G2 on `main` (not touched here). The person's words and the result: [design/20](../design/20-tailnet-sessions-panes-windows.md).
Waiting item 32 holds the questions. North star: points 2 (SSH and Tailscale made easy) and 1 (OpenCode-like UI:
session management, many sessions at once).

## What was done

- Read: CLAUDE.md, HANDOFF, NORTH-STAR, waiting-for-person (item 11), design/14 §14.11 and §14.14, design/16 §16.3
  and item 32, design/01 §2.1, RULES #152 and #153 (and #14, #154, #157, #163–#171 by search), the branch
  `windows/2026-12-18-tn` (`e96974c`) and its record through `git show`, and the code paths cited in design/20 §20.1.
- Written: design/20 (what exists, findings F1–F10, the three parts, stages, questions), the DESIGN index row, waiting
  item 32. No code, setting, protocol, test, STAGES or HANDOFF text changed; no protected file changed.

## How the facts were checked

- Read in the code at `eba098c`, not run: F1 (`roles.rs:34, 96-113`, `lib.rs:785-805` against `roles.rs:175-187` and
  `lib.rs:644`), F2 (`app.rs:1492-1515, 3677-3686`), F3 (`roles.rs:338-342`), the rest with the paths in §20.1.
- winit's Wayland limits: the doc comments of `winit-0.30.13/src/window.rs` lines 674, 699, 730 (the version in
  `Cargo.lock`).
- Not checked: anything against a real tailnet or tailscaled, any Windows behaviour (Alt+Shift with the input
  language switch, the firewall on discovery, the listener branch), how Tailscale reuses a removed device's name,
  a trial merge of `windows/2026-12-18-tn` (only `git diff --stat`).

## Choices made

- One new design file (20) rather than sections in 14 and 16: the three parts share the device list, the pane that
  shows another machine and the closing rule, so one place keeps them consistent; 14 and 16 are referred to.
- The recommendation on pairing is (B) although the person was first told (A): the comparison table of §20.3.2 shows
  that a code adds protection only against another OS user on an allowed shared device, while it would be haetty's
  first stored secret (waiting item 23). Written as a recommendation with both options open.
- F1 (Observe's `Attach`) is reported, not fixed: `roles.rs` is a protected area and this session's scope is design
  only. Proposed as stage TV0.
- Not pushed: `origin` (`dhwan0112/claude-code-config`) is a public repository and this session's instructions
  forbid public pushes; the branch is local until the person pushes or says so. Not merged into `main` (the other
  session's work comes first).
