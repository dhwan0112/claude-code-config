# Reports for Ghostty (drafts, not sent)

These are draft reports of libghostty-vt behaviours that haetty's differential
tests found (DESIGN.md §10.7 findings 1–3). The user decides whether to send
any of them; nothing here has been posted.

Before sending, read Ghostty's rules (`CONTRIBUTING.md`, `AI_POLICY.md` in
the Ghostty repository):

- Bugs go to an **"Issue Triage" discussion**, with its template filled in
  completely. They do not go to a new issue.
- AI use must be disclosed: the tool, and how much of the work it did.
- A person must review **and edit** AI-written text before it is posted.
- These drafts were written by Claude Code from haetty's tests and
  libghostty's source. Shorten them and put them in your own words.
- Search open and closed issues and discussions first.

Versions:

- haetty uses the `libghostty-vt` crate 0.2.2, which pins Ghostty commit
  `a887df42c56f6de86c0fe6da9c4eeca37931e083` (version 1.3.2-dev).
- The behaviours below were checked against that commit, and their source
  against Ghostty `main` at `5813c9461d5af78b6307a1254d00b1bc190eaccd`
  (2026-11-07). On 2026-11-09 the drafts were re-run on the pinned commit `e035beb` (see `repro/`).

| Draft | Finding | On the pin e035beb (2026-11-09) | Send? |
|---|---|---|---|
| [`01-tbc-0-toggles.md`](01-tbc-0-toggles.md) | TBC 0 toggles the tab stop | fixed by `bed20eb`; re-run on `e035beb`: fixed | no; kept for the record |
| [`02-origin-cha-moves-row.md`](02-origin-cha-moves-row.md) | CHA/HPA/HPR under origin mode move the row | fixed by `82df0be`; re-run on `e035beb`: fixed | no; kept for the record |
| [`03-render-state-unmarked-rows.md`](03-render-state-unmarked-rows.md) | the render state misses rows changed by a late grapheme join or a cleared spacer head | still present: re-run on `e035beb`, 5 of 6 cases stale (`repro/03-repro.c`) | the user's decision |

Findings 1 and 2 also explain why haetty's known-differences list holds them
(`docs/vtdiff/known.md`). With a libghostty-vt release built from a Ghostty
commit after the fixes, both entries would no longer be needed.

See also `libghostty-update-2026-11.md` (E5e): what a libghostty-vt update after 0.2.2 would change (survey, no version change).

## Other terminals' protocols (research, not reports)

- [`rex-program-status.md`](rex-program-status.md) (stage R0·R1, 2026-12-05): Superlogical's Rex, its Program
  Status Protocol (OSC 7501) and Program Resume Protocol (OSC 7577); what the installed Claude Code 2.1.336 sends;
  what an SSH tab without the remote daemon could learn from it (a proposal, not implemented); Rex's server–client
  channel against design/14.

- [`agent-programs-2026-12.md`](agent-programs-2026-12.md) (stage AR2, 2026-12-21): what Codex CLI, Gemini CLI
  and OpenCode document about OSC 7501, hooks, sessions, permission questions and login; from their official pages, nothing run.
  Rewritten 2026-12-27 for agy, OpenCode and Codex (Gemini CLI not included), with what is confirmed and what is
  inferred and what changed since 12-21.
- [`agy-terms-2026-12.md`](agy-terms-2026-12.md) (2026-12-27): agy's additional terms and FAQ, paraphrased, against
  haetty's way of observing it; the session's reading, not legal advice.
