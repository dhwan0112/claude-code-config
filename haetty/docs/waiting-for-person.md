# Waiting for the person

What a session needs from the person, one question each: what is needed, and what follows from each answer. Work
that is not blocked goes on meanwhile. An answered question moves, with the answer verbatim, into the record of its
stage in `docs/history/`.

## Open

1. **Tag, sign and publish 0.10.0** (2026-12-16).
   - The candidate is the tip of the branch `rel/0.10.0` (from `main` `55845b7`, with the named-test lines you
     approved on 2026-12-16). Its candidate check is running; the result and the exact commit are written here
     when it ends (record: [history/2026-12-16-rel7.md](history/2026-12-16-rel7.md)).
   - On PASS, in your own terminal, in `~/projects/claude-code-config/haetty`, with COMMIT that commit:

     ```
     git tag -a haetty-v0.10.0 -m "haetty 0.10.0" COMMIT
     git push origin haetty-v0.10.0
     HAETTY_MINISIGN_KEY=~/.minisign/haetty.key tools/release.sh haetty-v0.10.0
     ```

     Then look at the draft release on GitHub and publish it.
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
