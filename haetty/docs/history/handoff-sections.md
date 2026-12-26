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
