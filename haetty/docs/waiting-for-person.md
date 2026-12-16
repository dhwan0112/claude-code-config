# Waiting for the person

What a session needs from the person, one question each: what is needed, and what follows from each answer. Work
that is not blocked goes on meanwhile. An answered question moves, with the answer verbatim, into the record of its
stage in `docs/history/`.

## Open

1. **0.10.0: two more flaky tests in old commits, then the tag** (2026-12-16, stage REL10).
   - The sixth candidate check (`2e20dfb`) passed every step but check-range: 203 commits, 33 known, 3 failing.
     Each of the three failed one test that a later commit fixed, and nothing else:
     - `every_kind_of_peer_that_is_not_the_person_s_allowed_node_is_refused_with_its_reason` in `bf58728` and
       `415880a` (the inherited socket, fixed by `f1d5476`). 9 commits carry the unfixed test: `0c8d9e0`, `bf58728`,
       `136cf2d`, `dc945dd`, `f081938`, `415880a`, `ac24b5b`, `40470ba`, `e9c4b77`.
     - `a_second_request_within_five_seconds_kills_what_ignored_the_first_and_a_plain_child_ends_at_once` in
       `fcd77fc` (fixed by `ffaece0` and `c27db4f`). 7 commits carry it: `fcd77fc`, `4fb8645`, `db988c2`, `8c9d909`,
       `554078c`, `ffaece0`, `7cb9273`.
   - Needed: your approval to add `tools/known-gate-failures` lines naming only these two tests (`test=NAME`) for
     those 16 commits. Any other failing test there stays a FAIL.
   - Follows: approved, the lines go onto the candidate in a branch `release/0.10.0` (from `2e20dfb`, without the
     later work on `main`), the seventh check runs there (about 9 hours), and on PASS these commands are yours,
     with COMMIT the checked commit this file will then name:

     ```
     git tag -a haetty-v0.10.0 -m "haetty 0.10.0" COMMIT
     git push origin haetty-v0.10.0
     HAETTY_MINISIGN_KEY=~/.minisign/haetty.key tools/release.sh haetty-v0.10.0
     ```

     Then look at the draft release on GitHub and publish it. Not approved, 0.10.0 cannot be tagged under the
     "check-range with 0 failing" rule while these commits are in its range.
2. **shellcheck on kramers** (2026-12-15, the layered hooks).
   - Needed: `sudo apt install shellcheck` (Ubuntu 26.04 offers 0.11.0-2). A session does not use sudo.
   - Follows: the pre-commit hook refuses a commit that stages a `*.sh` while shellcheck is missing, so the hooks
     are turned on (`tools/install-hooks.sh`) only after it is installed. Until then they are written and
     self-tested, but off.
3. **Layer 3 on pauli** (2026-12-15).
   - Needed: whether haetty's full and long checks should run on pauli. haetty's documents name no pauli CI: the
     gate, check-range and the candidate check run on kramers through `tools/heavy.sh`.
   - Follows: "keep kramers" changes nothing. "pauli", and a stage is proposed for a runner there, with its folders
     kept apart from RAPID's and Rakazo's.
