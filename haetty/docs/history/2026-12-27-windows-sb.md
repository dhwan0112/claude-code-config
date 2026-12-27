# 2026-12-27: the system bar's measurement on Windows (stage SB)

The Windows check of `sysusage` that [2026-12-26-sysbar.md](2026-12-26-sysbar.md) left open, on the Windows PC
KDH02, branch `windows/2026-12-27-sb` from `haetty/sysbar` `cee46bb`. Nothing is on screen yet, so this is the
measurement only. North-star point 1 (the machine's load at a glance).

## What changed

Tests only, in `crates/haetty-gui/src/sysusage.rs`; the Windows reader behaves as before.

- `this_machine_gives_a_sample` prints how long each sample took.
- `cost` runs on Windows too: `process_cpu` has a `GetProcessTimes` twin, `Counted` is no longer Linux only.
- `windows_live` (new, `#[ignore]`): the time of the adapter list, every adapter with its raw type flags, then 40
  samples a second apart with the time of day, to lay beside Windows' own counters. `win::adapters` is `pub` for it.

## The machine

Present: AMD Radeon 780M (bus `c9`) and Radeon RX 7800 XT (bus `03`), driver 32.0.32031.5009. The Intel Arc B580 is
a phantom device (`CM_PROB_PHANTOM`, not connected), so **the three-card check was not possible**. The PC was in use
and other builds ran: 49 to 97 % CPU. All numbers are from a debug build.

## Results

- **Checks.** `cargo test -p haetty-gui --bin haetty` with the filters `sysusage:: sysbar:: config:: keymap::
  settings::`: 79 passed, 0 failed, 2 ignored (`cost` and `windows_live`, both run on their own, passed).
  `cargo clippy --tests --no-default-features --target x86_64-unknown-linux-gnu -p haetty-gui`: no warning.

- **Cards.** `7800` (`03:00.0`), then `780M` (`c9:00.0`): bus order, short names as designed. `D3DKMTEnumAdapters2`
  also gave a third adapter, vendor 1414, without a name or a bus address: left out.

  | Adapter | Type flags | 0 render | 2 software | 6 indirect | 11 compute only |
  |---|---|---|---|---|---|
  | RX 7800 XT | `0x231b` | 1 | 0 | 0 | 0 |
  | 780M | `0x2323` | 1 | 0 | 0 | 0 |
  | vendor 1414 (software) | `0x105` | 1 | 1 | 0 | 0 |

- **Values** against `Get-Counter` in another process at the same time (`GPU Engine` summed per card and engine type,
  the busiest type taken; `Memory\Available Bytes`; `Processor(_Total)`), one sample a second, 35 s of overlap:

  | | haetty mean (range) | Get-Counter mean (range) |
  |---|---|---|
  | CPU | 73.6 (49–97) | 74.3 (47.9–97.2) |
  | RAM | 66.7 (65–69) | 66.7 (64.9–68.7) |
  | 7800 | 2.5 (2–4) | 2.5 (2.0–3.7) |
  | 780M | 4.9 (4–6) | 4.9 (4.0–5.6) |

  This is the same PDH source read by another program, not Task Manager's window. GPU load stayed at 2 to 6 %, so it
  says little about a busy card.
- **The first sample is slow:** 571 to 960 ms in 15 fresh processes; the later ones 2.3 to 12.7 ms, median 3.6 ms.
- **Where that time goes:** opening the PDH counter. A script making the same system calls (C# in PowerShell, not
  haetty's code), 7 fresh processes: the adapter list (`D3DKMTEnumAdapters2`, four queries per adapter) 1.7 to 2.4 ms,
  0.6 to 0.7 ms the second time; `PdhOpenQueryW` 1.0 to 1.2 ms, **`PdhAddEnglishCounterW` 700 to 1019 ms**, the first
  `PdhCollectQueryData` 0.8 to 1.4 ms. haetty's own `win::adapters`, in
  6 more processes: 0.55 to 0.71 ms.
- **CPU cost** (`cost`, 30 s each): at 1000 ms 31 samples, 891 ms CPU in all; at 200 ms 147 samples, 453 ms, 3.1 ms
  per sample, 1.5 % of one core. The 1000 ms run came first in its process and holds the first sample's cost. At
  3.1 ms per sample, 1000 ms would be about 0.3 % of one core (computed, not measured on its own).

## What follows for SB1

- design/23 §23.9: one `Sampler::sample` on the main thread before the first frame would hold the window back by the
  first sample's time. The adapter list alone is quick enough for the main thread, so the cards' cells can be there
  in the first frame with `--`, and PDH is opened on the sampler thread.
- From the code, not measured: dropping the `Runner` joins its thread, so a window closed, or `sysbar = off` set,
  during the first sample would wait for that sample.

## Not run

- Three cards: the B580 is not connected.
- Ctrl+Shift+Enter's window (all its cases in dev-commands' list, the Korean IME included): needs the focus and keys.
- Task Manager's window side by side; a card under high load; a remote or indirect display adapter; an NPU.
- A release build's cost and first-sample time; `pdh.dll` in the build-shape step (SB1, waiting item 72).
- `tools\gate.ps1`: the change is tests in one module; what ran is above.

## Pushed with failing unit tests

The pre-push checks (workspace build, unit tests) did not pass on Windows, and the person allowed this one push
without them (2026-12-27). In the isolated test environment three `haetty-gui` tests fail, the same three on `cee46bb`
without this change:

- `reftest::reference_frames`: 24 Windows frames (`git-*`, `panes-*`) are not on this branch.
- `gitrepos::tests::real_repositories_their_worktree_and_a_folder_that_is_not_one` and
  `gitscreen::tests::a_worktree_is_added_at_the_computed_path_and_removed_after_a_confirmation`; the branch
  `windows/2026-12-24-wincheck`, not merged, changes both files for worktree paths.

Outside that environment, as the hook runs them, three `gitops` merge and rebase tests fail too; the cause was not
checked.

## Choices made

- design/23, HANDOFF, dev-commands and `docs/code/haetty-gui.md` are not edited here: SB1 is changing them on kramers
  now, so their wording goes to that session as text. `docs/code/haetty-gui.md` still says the Windows reader has not
  run and that `cost` uses `getrusage` only.
- No fix to the first sample here: which way the window takes is SB1's.
