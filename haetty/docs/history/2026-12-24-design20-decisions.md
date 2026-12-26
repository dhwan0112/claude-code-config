# 2026-12-24: the person's decisions on design 20 (Q1–Q15) and waiting item 33

Design: [design/20](../design/20-tailnet-sessions-panes-windows.md) §20.8. The design session's record:
[2026-12-24-tnview-design.md](2026-12-24-tnview-design.md). Relayed to this session from the person's conversation.

## The person's words

- 13:00 KST, on the first step of the panes: "1~3번 권고대로" (items 1 to 3 as recommended: two panes first, saved in tab
  sets, one pane when the window is narrow).
- 14:15 KST, on design 20: "전부 권고대로" (all as recommended), with these points spelled out:
  - Q1 is (B); Q5 is "close = detach"; Q11 approves TV0's protected-area fix.
  - Q13: the PV stages come after G2 and before G3, in the order of §20.6.1.
  - Q14: "폰트는 항상 ibm plex계열로" (the font always of the IBM Plex family): IBM Plex Mono as the default, today's
    fallback list when it is not installed; if existing reference frames change, the person sees the before and after
    frames and approves them separately.
  - Q15: two panes first, saved in tab sets, one pane when narrow: approved at 13:00 KST with the words above.

## What each answer fixes

| Q | Decided |
|---|---|
| 1 | (B): the same-account rule of §14.14.4 stays the boundary; allow entries graded `view`/`input` and pinned to the node's `StableID`; `haetty tailnet allow/deny/list` on the listening machine only; no pairing code and no stored secret; no "all my devices" value; `tailnet-listen` stays `off` by default |
| 2 | a `View` role in the daemon; bare entries written before keep `input` |
| 3 | (iii): the person's own online, untagged devices are asked while Fleet or the session browser is open (and on `r`), at most 8 at a time; nothing in the background |
| 4 | Fleet and the session browser open tailnet links while open, never ssh |
| 5 | closing a tab or a window of another device's session detaches it; `End session on HOST` ends it |
| 6 | the sidebar undocks before the panes fold; `pane-min-cols = 80` |
| 7 | at most 4 panes, the column/row/cell model |
| 8 | the keys of §20.4.3; the Alt+Shift presets only after the Windows check |
| 9 | one session in two windows: the size of the window last focused or typed in |
| 10 | one process per window; positions restored except on Wayland |
| 11 | TV0 approved: the protected fix of F1, a stage of its own |
| 12 | saved tab sets may hold several windows |
| 13 | PV after G2, before G3: TV0 → MV1 → TV1 → TV2 → MW1 → MV2 → TV3 → MW2; TS-W on the Windows PC beside them |
| 14 | `font-family` default IBM Plex Mono, today's list as the fallback; changed reference frames shown before and after, approved separately |
| 15 | MV1's scope approved (two panes first, tab sets, one pane when narrow) |

## What the answers do not approve

Each stage's DESIGN §2 sentences and reference frames, and each protected-area or protocol change other than TV0's,
come with the stage and are approved when it starts (STAGES "PV"). MV1's new frames are within Q15's scope; a change of
an existing frame is shown before and after (Q14's rule, applied to every stage).

## Where it went

- design/20: status line and §20.8 "Decided".
- STAGES: section "PV" (TV0 written in full; the others with their approved choices and what each still needs).
- HANDOFF "Next session": PV after G2.
- waiting-for-person: item 33 (numbered 32 before G2 took that number on main) answered and moved here.
- The font (Q14) is a small stage FP of its own in PV. It does not block MV1 and may run beside it. kramers has IBM Plex
  installed (`fc-list`: 146 faces under `/usr/share/fonts/truetype/ibm-plex/`, read 2026-12-24) and the reference
  frames are images with a font fingerprint (`docs/code/haetty-gui.md`, "fonts.txt"), so FP changes every Linux frame
  there: the before and after frames go to the person first (Q14). Choice made: FP is not put between TV0 and MV1,
  because waiting for that approval would hold MV1; whichever comes second updates the other's frames.
