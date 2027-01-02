# A macOS file for releases, prepared for 0.14.1 (2027-01-02)

Branch `haetty/macos-release-file`, on `main` at `69948aed`.

## The request

The person asked in the macOS session whether macOS could be released first, by itself. Both that session and the
coordinating one advised against it: an installed haetty reads the manifest of the newest release only, and a manifest
without a file for its system is an error there, so a release with a macOS file alone would show that error on Linux and
Windows at every check until the next full release (read in `crates/haetty-update/src/flow.rs`, at `main` and at
`haetty-v0.13.0`; not run).

The person's answers, relayed by the coordinating session: the same version number for all systems; 0.14.0 without a
macOS file and 0.14.1 with one, prepared now ("일단 권고안대로", item 243); no Apple signature or notarization, and Intel
only ("권고대로 승인", item 244).

Not done here: a tag, a signature, an upload, the merge into `main`.

## What was added

- `tools/release-macos.sh`: builds the file on a Mac from a tag or commit.
- `tools/release.sh --macos FILE`: takes that file as the third asset. Without the option nothing changes.
- `tools/macos-archive.py`: packs the file and checks it, for both.
- README (macOS, under "Installing a stable haetty"), SELF-HOSTING (the release's steps and the macOS check), the tools'
  page, item 50 of the person's checks.

## Choices made

- The file is built on a Mac and carried to the Linux machine by the person. No script or session sends it.
- It is checked before the Linux and Windows builds start, so a wrong file costs no build, and its copy once more after.
- Python packs it, because macOS's `tar` has no option for fixed times and order. Without `python3` the script stops
  with one line and installs nothing.
- `candidate-check.sh` is not ported. It needs bash 4, `/proc`, Xvfb and GNU options. SELF-HOSTING names what is run on
  macOS in its place.
- Only `haetty` is asked for its commit. The first real build was refused because the check asked `haetty-headless` too,
  which does not carry one; the self-tests had not shown it, as their stub programs both did.
- Two pipes into `grep -q` under `pipefail` (`tools/release.sh`, `scripts/gate.sh`) became here-strings. shellcheck 0.12.0
  warns about them (SC2337), and the commit hook refuses a changed script with a warning. What they test is the same.

## Checks, on macOS 15.8.5, Intel

| What | Result |
|---|---|
| `tools/test-release.sh` | 24 passed, 0 failed (12 before) |
| the case without `--macos`, run with `main`'s `release.sh` | passed: the same output, manifest arguments and files |
| `tools/test-release-macos.sh` | 13 passed, 0 failed |
| `tools/release-macos.sh 69948aed`, twice, separate build folders | the same 6299844 bytes, SHA-256 `2cd3699c…5986c0` |
| both programs unpacked under the test folder, `--version`, `HAETTY_INSTANCE=dev` | `haetty 0.14.0 (commit 69948aedb900, …)` and `haetty-headless 0.14.0`, exit 0 |
| the person's home path in the programs | not found |
| `spctl --assess` on the unpacked `haetty` | rejected, as expected without a signature |
| the README's `xattr` line, on two small files unpacked from a quarantined archive | the mark was there and is removed |
| all tests of `69948aed`, before batch 17 | 2690 passed, 18 failed (all `sudo::`), 23 ignored; clippy clean |

The 18 `sudo::` tests are repaired by `2ec8540d`, which is not on `main` yet; the numbers are taken again once it is.

## Not checked

- The Linux side with real builds: `release.sh --macos` ran with stub programs only, and on macOS only.
- A file downloaded by a browser and opened, and the in-app update with a real macOS program (person's checks, item 50).
- haetty's windows and a long run on macOS: there are no window checks and no soak there.
- Any macOS other than 15, and Apple silicon.
