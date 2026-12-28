# Where the old HANDOFF sections went

Moved verbatim from `docs/HANDOFF.md` section 7 in stage G0 (2026-11-09). Section numbers below are the old
HANDOFF's.

| Old HANDOFF section | Now |
|---|---|
| Title notes, §1 Goal, §2 What exists, §3 Verified (incl. sizes, not verified), §5 Decisions, §7 Long-term direction, §8 audit | [history/2026-11-04-05-milestone-1.md](history/2026-11-04-05-milestone-1.md) |
| §4 Pitfalls (full text) | [history/pitfalls.md](history/pitfalls.md); one-line list in §4 here |
| §6.1–6.3 | here, unchanged |
| §6.4 entries of 2026-11-05 (P0–P6, reviews, rename), ccx comparison | [history/2026-11-05-milestones-2-3.md](history/2026-11-05-milestones-2-3.md) |
| §6.4 entries of 2026-11-06 up to the 0.2.0 candidate (test isolation, themes, installers, v0.1.1, S0–S5, the thread leak) | [history/2026-11-06-themes-to-v0.2.0.md](history/2026-11-06-themes-to-v0.2.0.md) |
| §6.4 entries from T1 on (T1–T7, U1–U6, V1 …) and new records | [history/2026-11-06-07-stages-t-u-v.md](history/2026-11-06-07-stages-t-u-v.md) |

References like "HANDOFF §3" or "§6.4" in older text mean these places.

## Moved from HANDOFF "Next session", item 1.–8. (2026-12-26, the merge of G4 and G5)

Moved verbatim to keep what every session reads under 24000 bytes (`tools/check-docs.py`) when the Next line gained
main's protocol 34 and the `rel/0.12` rule; HANDOFF keeps a one-line summary that points here.

  1.–8. **P7's and P8's implementation** (the person, 2026-12-05): R0·R1, R2, T1·P-R1, R3, R4·R5, R6, R7, TS, TM
     (done) → FL (done 2026-12-16) → R8, AD (done 2026-12-17; records [R8](history/2026-12-16-r8.md),
     [AD](history/2026-12-16-ad.md); FL-1·2, R8-1…3 and AD-1 (2026-12-14) given) → D1 (done 2026-12-17; design/16
     22–28, TM-1·2, item 29's build decided 2026-12-13; 30–32 design only). Content, tests, size: design/14 §14.9–§14.11,
     design/15 §15.5; common rules and approvals: STAGES "PQ", "R, T and D". Not in the order: D2, J1–J5.

## Moved from HANDOFF "Next session" (2026-12-28, batch 2, to keep what every session reads under 24000 bytes)

From "Next":

- **Next:** the person's order. Git screen G1–G5 done ([G3](history/2026-12-24-g3.md) links G1, G2; [G4](history/2026-12-25-g4.md),
  [G5](history/2026-12-25-g5.md), both merged 2026-12-26). `main` is protocol 34 (G5; 33 kept for TV2's branch, never
  released), so its next version is 0.13.0; 0.12.x fixes go on a branch `rel/0.12` from `haetty-v0.12.3` (or the
  candidate `dfe581e`) by cherry-pick, never merged back (SELF-HOSTING "Releases"). Now PV ([STAGES](STAGES.md) "PV"):
  TV0, MV1, TV1's closing part done (the rest of TV1 with TV2), TV2, MW1 (merged 12-27, `9b7a872`; Windows
  checked there); 0.13.0's candidate `efac9f6` passed ([record](history/2026-12-27-rel130.md)); batches
  1 and 1.5 merged 12-28 ([record](history/2026-12-27-batch1.md)). Open for the person: 2, 3, 10, 11, 23, 26, 27, 29, 31, 37, 38.

From the order, item 9:

  9. **P9:** its pieces are built and in 0.11.0 (`haetty merge`, `selection-esc`, the narrow-sidebar mark, the Code Mode
     check). Open: the Windows night-run items go to PW;
     the junction case: [record](history/2026-12-04-pw4-merge.md).

From "PW: what is left on Windows":

  `windows/2026-12-02-pw` to `-06-pw5` are merged. PW6 (2026-12-17) pushed
  `windows/2026-12-17-pw6` and `windows/2026-12-17-wc` (Rust catch-up); the next is `windows/<date>-pw7`. Record:
  [history/2026-12-17-pw6.md](history/2026-12-17-pw6.md).

The "Done" line as it was:

- **Done:** every stage up to TS, then D29 (remote install's glibc check, `wait worker --host`'s version
  check), B29 (Linux builds for glibc 2.35), TM (protocol 29), REL10 (0.10.0, published 2026-12-17), NC (no comments in code, hooks off), D1 ([record](history/2026-12-16-d1.md)), FC (store; C open: [record](history/2026-12-18-fc.md)), F (timing tests: [record](history/2026-12-18-f-timing-tests.md)), G1–G5 (merged 2026-12-26).

From "PW: what is left on Windows", a line of checks already recorded:

  - 2026-12-22 ([record](history/2026-12-22-windows-check.md)): Windows gate `-Light` (dev-commands); 0.12.0's Windows check: [record](history/2026-12-23-windows-check.md).
