## haetty-update

haetty's updates (stage PU, `docs/DESIGN.md` §2.4, §3.17): what a release is (`manifest`), versions, the archive reader, the installed layout shared with `tools/install-stable.sh`, and the updater's state files. The network and the signature check are `net` and `sign`.

### `crates/haetty-update/examples/fake_release_server.rs`

TEST ONLY: serves a folder as a release over HTTPS on localhost with the TEST-ONLY certificate, for `scripts/e2e/update.sh` and `scripts/e2e/windows/update.ps1`.

```text
fake_release_server DIR
```

- Every file of DIR is served at `/r/<name>`.
- `manifest.json` is signed with the test key on each (re)load; the signature is at `/r/manifest.json.minisig`.
- The port is written to `DIR/port`. Touching `DIR/reload` makes it read the folder again.

### `crates/haetty-update/src/archive.rs`

Takes the named files out of a release asset (`.tar.gz` for Linux, `.zip` for Windows), in memory, after its sha256 matched the signed manifest.

- Refused, the whole archive: an entry with a folder in its name, `..`, an absolute path, a link or a device; a named file missing or there twice; an encrypted or zip64 entry; more than `MAX_FILE` (128 MiB) in a file.
- Entries not named in the manifest are passed over.
- miniz_oxide (already in the binary for PNG) inflates; no archive crate.
- `check_name` allows a plain name at the top level. `extract` picks the reader by the asset name's ending.
- `untar_gz`: one gzip member (RFC 1952 header), ustar entries only. Links, devices, folders, pax and GNU long names are refused because `release.sh` writes plain ustar files only. The gzip CRC and size are not checked; the sha256 of the whole asset is.
- `unzip`: stored or deflated entries; no zip64, no encryption. The end of central directory is searched in the last 22..(22 + 65535) bytes. A Unix link or device (the mode in the high 16 bits of the external attributes) is refused; folders end in `/` and fail `check_name`.
- The `tar_gz` and `zip` writers (plain and hostile archives) exist under `test` or the `test-support` feature, for the tests here and in `tests/`. A test feeds any bytes and the real archives cut or flipped anywhere: no panic.

### `crates/haetty-update/src/exact.rs`

The release of one exact version and commit (stage R5, `haetty remote install`): the same signed `manifest.json` and the same keys as the update's `flow::check`, but the manifest must be this build's own version and commit (not a newer one), and the asset is the one of a named target (the remote's, not this machine's).

- `accept`: the manifest is `version` at `commit` (the manifest's 40 hex digits start with the build's short commit) and has an asset for `target`.
- `github_tag_api`: GitHub's release list entry of one version's tag.
- `fetch` returns the signed release of exactly that version and commit from `origin`, its signature checked against `keys`. `download` puts the asset into `dir`, checks the manifest's size and sha256, and takes the named files out.

### `crates/haetty-update/src/flow.rs`

The update's steps (`docs/DESIGN.md` §3.17), in the order nothing unverified is trusted:

1. `check`: the latest release's `manifest.json` and `manifest.json.minisig` (from GitHub's "latest release", or `update-url`), the signature checked against the built-in keys, then the version: newer than this one, and this one at least `min_update_from`. A manifest not newer is "up to date", also when a signed older manifest is served again (no going back).
2. `download` (only after the person pressed "Download and install"): the asset of this platform to a temporary file in the state folder (`dir`, the instance's `update/`), resumed where an earlier try stopped; its size and sha256 compared with the manifest; the named files taken out (`archive`). Anything wrong: the files are removed and the reason is one line. The partial file is kept for a resume only when something came and the server was not refused.
3. `install` (`layout`): a new version folder and the link switched, or (b) the executable replaced; the start guard written (`state::set_pending`). The new executable must report its commit (`--version`) before the link moves (`self_check`: `<exe> --version`, outside any instance, names the commit). A start refused with "Text file busy" (ETXTBSY) is tried again, up to 8 tries 50 ms apart; any other error ends at once.

- `GITHUB_API` is the repository's latest release; `GITHUB_HOSTS` are the hosts a GitHub release may be fetched or redirected from. `Origin::Url` is `update-url`: a folder with `manifest.json`, its `.minisig` and the assets. `Origin::hosts` gives the hosts allowed for the origin's requests and redirects.
- `Fetch` is how the bytes come (`net::Https`, or a test's): `get` a small document (at most `max` bytes); `get_to` appends a large one to `out` from byte `from` (HTTP `Range`) and calls `progress(done, total)` after each chunk.
- `host_of`: `https://host[:port]/…` gives `host[:port]`; nothing for another scheme. `loggable` drops the query and fragment, for logs: download links carry signed tokens.
- `Release` (a release found newer than this build; `check` returns it in `Found`): `base` is where the assets are (`…/releases/download/TAG/` or `update-url/`); `blocked` is why this build cannot install it (too old for an in-app update), when so.
- `Done` (what an install did): `new` is the new version folder (or `single`); `previous` is the version before (or `single`), the rollback target.

### `crates/haetty-update/src/hash.rs`

SHA-256 (FIPS 180-4), here because the Windows build has no crypto crate to borrow it from (Schannel does its TLS) and one function does not justify a dependency. Checked against the standard's test vectors in the file's tests.

### `crates/haetty-update/src/layout.rs`

The installed layout (`docs/DESIGN.md` §3.15, §3.17), in Rust so that `tools/install-stable.sh` (through `haetty install-layout`) and the in-app update use the same code.

- Linux: `<prefix>/.local/opt/haetty/<version>/` (read-only: files and folder 0555) and the link `<prefix>/.local/bin/haetty` pointing at `<version>/haetty`, switched atomically (a new link renamed over the old one).
- Windows: `<prefix>\Programs\haetty\<version>\` (read-only attribute) and the junction `…\haetty\current` pointing at `<version>`. A junction cannot be replaced in one step: `switch_junction` makes `current.new.PID`, renames `current` to `current.old.PID`, renames the new one to `current` and removes the old one. A start in that instant finds no `current`. A refused rename is tried again for up to 2 s; if the new junction still cannot take the place, the old one is put back, so a failed switch leaves `current` on the version before (or, when that fails too, there is no `current` and the error names `current.old.PID`; nothing repairs that by itself, but a version folder's own `haetty.exe install-layout activate <version> --opt <the versions folder>` makes `current` again). Junctions left under these two names by the same process are removed first.
- `<version>` is `<crate version>-<12-digit commit>`, like `0.3.2-622d629bb224` (`version_name`). Older versions stay for rollback; `prune` keeps the newest few.
- `Form` is how the running executable was installed (stage PU, U0): `Versioned` (a) a version folder and the link (`install-stable.sh`, `.ps1`, or an earlier update); `Single` (b) one executable anywhere, in a folder this user may write; `Dev` (c) a dev instance or a cargo build, never updated; `NoWrite` (d) no write permission where it would have to write. `refusal` says why an update cannot be applied here (`None`: it can). `detect` takes the canonical path of the running executable and the instance name. A cargo build is a folder `target` or `target-*` with `debug`, `release`, `dist` or a target triple anywhere below it, or a file `NAME-<16 hex>` in a folder `deps` (2026-12-20: a window from `target-win\stable-install\...\dist\deps` was `Single` and updated itself).
- `link_of`: `<prefix>/.local/opt/haetty` gives `<prefix>/.local/bin/haetty`. `active` is the version folder the link points to; Windows junction targets may come back with a `\\?\` prefix, so the last part is the name either way.
- `headless_name` is `haetty-headless`'s name beside the executable (on Windows the claude proxy of shell tabs runs it).
- `installed_text` is the text of a version folder's `INSTALLED` file, stamped now; `Installed` is what it records.
- `rename_version`: macOS refuses to rename a folder that is not writable, so there the version folder is made writable for the rename and read-only again after it; elsewhere it is a plain rename.
- `put_version` writes `files` (plain names) as the version folder `opt/name`: into `opt/.name.partial` first, `INSTALLED` beside them, everything read-only (on Windows the files carry the attribute, as `install-stable.ps1` does), then renamed into place. An existing folder of that name is kept (an error). `remove_version` removes a version folder completely, or not at all while a program of it runs (`in_use`: on Linux a `/proc/*/exe` in the folder; on Windows `haetty.exe` or `haetty-headless.exe` cannot be opened for writing, a sharing violation; elsewhere it is not asked). It renames the folder to `.<name>.removed` before it deletes anything, so a removal that stops half way leaves no folder that counts as a version.
- Windows refuses to rename a folder while a file in it is open (access denied or a sharing violation): a virus scanner, the search indexer or a reader of the versions folder; such readers are gone within milliseconds, so `rename_into_place` retries the rename for up to 2 s (`rename_patiently`, which `switch_junction` uses too).
- `activate` points the link at `opt/name` and returns the version it pointed at before. A real file at the link's place is not replaced.
- `Version` here is an installed version: a real folder of the versions folder holding `INSTALLED`. Never the link (on Windows the junction `current` lies in the versions folder), another link, a staging folder (`.<name>.partial`) or a removed one (`.<name>.removed`); only `list` makes one, so `prune` and a rollback target name versions only. `list` is newest first (by the `installed=` line), with the active one marked. `prune` keeps the active one, those named in `also` (`install` names the version active before it and the version that installs, which `pending` names for a rollback), the `keep` newest others and every version still running, which goes with a later `prune`. It first deletes what an earlier removal left as `.<name>.removed`.
- Form (b): `replace_single` puts `new` in place of the running `exe`, the running file renamed to `<exe>.old` beside it (Windows lets a running executable be renamed, not removed); restored on failure. `clean_old` removes `<exe>.old` at the next start. `rollback_single` puts the `.old` file back in place of the executable, keeping the newer one as `.new`.
- Windows directory junctions (mount-point reparse points) are made without a shell (`CLAUDE.md`: no shell at run time). `create` makes `link` a junction to the folder `target`.

### `crates/haetty-update/src/lib.rs`

- `now_ms`: milliseconds since the epoch.
- `rfc3339_s`: `YYYY-MM-DDTHH:MM:SSZ` of seconds since the epoch (UTC; no date crate). Days from civil follow Howard Hinnant's algorithm.

### `crates/haetty-update/src/manifest.rs`

`manifest.json`: what a release is (`docs/DESIGN.md` §3.17). Written by `tools/release.sh` (through `haetty release-manifest`, so one implementation writes and reads it) and signed with minisign. The updater trusts nothing in it before the signature is checked.

```json
{"format":1,"name":"haetty","version":"0.4.0","commit":"<40 hex>","built":"2026-11-16T00:00:00Z",
 "protocol":12,"min_update_from":"0.3.2",
 "assets":[{"target":"x86_64-linux","file":"haetty-0.4.0-x86_64-linux.tar.gz","size":123,
            "sha256":"<64 hex>","files":["haetty","haetty-headless","LICENSE","THIRD-PARTY-NOTICES.md"]}],
 "notes":"the CHANGELOG section","next_keys":[]}
```

- `FORMAT` (1): a manifest of another format is refused.
- `NOTES_MAX` (8000): longest CHANGELOG section kept, in characters. `ASSET_MAX` (256 MiB): largest asset accepted. `FILES_MAX` (16): most files in an asset.
- Asset `target` is `x86_64-linux` or `x86_64-windows`. `this_target` is this build's; on macOS it is `x86_64-macos` or `aarch64-macos`, which no release has, so an update there ends with "no asset" before anything is downloaded. `sha256` is lower-case hex. `files` are the plain file names the archive must hold; only these are taken out (`plain_name`: no folder, no `..`, nothing a file system could read as a path or a device).
- `next_keys`: key rotation, design only (`docs/DESIGN.md` §3.17): public keys the next releases may be signed with.
- `asset` returns the asset of this build's target. The parser takes any bytes without panic, and what parses round-trips (tested).

### `crates/haetty-update/src/net.rs`

HTTPS for the updates (stage PU, U0's choice): `ureq` 3.

- On Linux, rustls on the `ring` provider and the system's trust store (`rustls-platform-verifier`); on Windows, the system's Schannel (`native-tls`) and its certificate store.
- HTTPS only. Redirects are followed by hand, at most five (`MAX_REDIRECTS`), only to the origin's hosts (`flow::Origin::hosts`). No setting turns certificate checks off.
- `HTTPS_PROXY` / `ALL_PROXY` / `NO_PROXY` are honoured (ureq reads them).
- The only header besides what HTTP needs is `User-Agent: haetty/<version>` (and `Range` for a resume); no identifier, statistic or session information is sent.
- `TIMEOUT` (30 s) is one request's limit (connect, headers, body). `Https::new` takes the allowed `hosts` and the timeout; the User-Agent carries this build's version (its old comment named a `version` parameter that does not exist).
- A server that ignores the range (status other than 206) sends everything, so the file starts again.
- Test builds only (`test-support`): `test_roots` trusts the test CA in `$HAETTY_UPDATE_TEST_ROOT` (PEM) instead of the system store.

### `crates/haetty-update/src/sign.rs`

The manifest's signature (`docs/DESIGN.md` §3.17): minisign's format, ed25519 over the BLAKE2b-512 of the file ("ED", prehashed; the legacy unhashed "Ed" signatures are refused), checked with the pure-Rust `minisign-verify`. haetty never signs: the person signs with minisign or rsign2 and their own secret key (`tools/release.sh`).

- The public keys are built in from `assets/update/haetty.pub` (`RELEASE_KEYS`): one or more minisign public key files, concatenated; the person's key since `29c490a` (`docs/SELF-HOSTING.md`, Releases). A build with the file empty checks for updates but installs none (`have_release_key`).
- `keys_in` reads a `minisign.pub`-style text: base64 lines, `untrusted comment:` lines skipped. `trusted` gives the keys this build trusts.
- A build with the `test-support` feature (the tests' builds only) also trusts the test key in `tests/TEST-ONLY-*`; it is never in a shipped build (`tests/update.rs` checks the dist binary for it).
- `verify` checks a `.minisig` file's text over `data` against `keys`: one key must match it.

### `crates/haetty-update/src/state.rs`

The updater's files in the instance's state folder (`<state>/update/`): when the last check ran and what it found, and the start guard of a freshly installed version (`docs/DESIGN.md` §3.17).

- `check`: `last_ms=`, `failures=`, `latest=` (a newer version found, or empty), `note=` (one line).
- `pending`: written when an update is installed (`set_pending`): `new=` (the version folder, or `single`), `previous=`, `starts=`, and once a start was counted `by=PID:START` (`Proc`: the counted process and its start time) and `at=SECONDS` (the time of the count, since 1970). The three older lines stay first and as they were, because 0.11.0 to 0.13.0 read `new=` from this file and ignore lines they do not know. A first start of the new version sets `starts` to 1; staying up for `CONFIRM_AFTER` (20 s) removes the file (`confirm`). The temporary file of a write carries the writer's PID, so two starts do not write into one.
- `note`: the line the panel shows after an automatic rollback, until the person has seen it (`take_note` returns it once).
- `EVERY` (24 h) between two checks. `next_due_ms`: a day after the last; after failures 2, 4, then 8 days.
- `begin_start(dir, me, this, now, alive)` runs at start for the version `me` (its folder name, or `single`) and returns a `Start`. `this` is the starting process, `now` the time in seconds, `alive` says whether a recorded process still runs; all three come from the caller, so this crate asks the system nothing. `Normal`: not an update's first starts. `Watch`: the first start of the new version, counted with `this` and `now`; confirm it after `CONFIRM_AFTER`. `Beside`: a start was counted no more than `BESIDE_FOR` (120 s) ago, is unconfirmed, and its process still runs and is not `this`; nothing is written, and the caller confirms as for `Watch`. `RollBack`: a start was counted and its process is gone, was not recorded, cannot be read, is `this` itself, or was counted more than `BESIDE_FOR` ago or at a time ahead of `now` (a clock that went back is not trusted); the file is removed and the caller goes back to `previous`.
- `mark_up` is written once the window of version `name` exists, so the restart's watch knows a quick end was the window closing (its last tab ended), not a version that cannot start; and by a start that the daemon of another version refused (`haetty-gui`'s `updater::refused_start`), which is no failure of the new version either. It returns the write's result. `take_up` tells whether version `name` left the mark, and forgets it.
- `forgive_start(dir, me, this)` takes the count of the pending version `me` back when `this` is the counted process (or none was recorded) and returns a `Forgiven`: `NotPending` (nothing pending for `me`), `NothingCounted` (no start counted, or another process's), `TakenBack`; an error when the file cannot be written. The `by=` line stays. Only the refusal of the protocol calls it.
- `forgive_quick(dir, me, this)`: for an ordinary end before the update is confirmed. `NotPending` as above; `NothingCounted` when no start is counted or the counted process is not exactly `this`; `Spent` when `pending` already has `quick=1`; else it writes `quick=1`, takes one start back and returns `TakenBack`. `quick` stays through the next `begin_start` and goes with `pending` (`confirm`, a rollback, `set_pending`).
- `fail_start(dir, me, this)` is the other end: a start that failed with an error removes its own `by=` and `at=` lines and keeps the count, so the next start rolls back whether this process still runs or not. `false` when `this` is not the counted process or nothing was counted (a forgiven start therefore changes nothing here).

### `crates/haetty-update/src/testkey.rs`

TEST ONLY (feature `test-support`, never in a shipped build): a fixed ed25519 key that signs the tests' manifests in minisign's format (prehashed "ED"), so the tests can make good, bad and foreign signatures. Its public half is `tests/TEST-ONLY-minisign.pub`; a build with this feature trusts it (`sign::trusted`).

- `SEED` is public on purpose; it signs nothing but test data. `OTHER_SEED` is a second key, for "signed by another key".
- `public_line` is the public key line (`minisign.pub`'s second line) of a seed. `sign_with` makes a `.minisig` of `data` (prehashed) with a trusted comment; `sign` signs with the test key.
- Tests check that the committed public file is this seed's key, that good, changed and foreign signatures behave, and that the legacy unhashed form is refused.

### `crates/haetty-update/src/testserver.rs`

TEST ONLY (feature `test-support`): a small HTTPS release server on 127.0.0.1 with the TEST-ONLY certificate (`tests/TEST-ONLY-server.pem`, signed by `tests/TEST-ONLY-ca.pem`), for the update tests and the end-to-end scripts (`examples/fake_release_server.rs`).

- It serves files by path, honours `Range`, and can redirect, answer late, or break a download off once.
- It listens on 127.0.0.1 and, where it can, on ::1 with the same port: a Windows client resolves `localhost` to ::1 first and waits two seconds on a closed port before it tries 127.0.0.1.
- `CA_PATH` is the CA the client must trust (`HAETTY_UPDATE_TEST_ROOT`).
- Knobs: `Redirect(url)` answers 302 to that URL; `delay` waits before every answer; `cut_once` breaks the next full-file answer off after that many body bytes (once); `seen` records requests (path and the `Range` header) for the tests.

### `crates/haetty-update/src/version.rs`

Release versions: `MAJOR.MINOR.PATCH` with an optional pre-release (`-rc.1`), compared as semver does: a pre-release is lower than its release; build metadata `+…` is ignored.

- `pre` holds the dot-separated identifiers after `-`; empty for a release.
- `parse` accepts `0.3.2`, `v0.3.2`, `haetty-v0.3.2`, `1.0.0-rc.1`, `1.0.0+build`.

### `crates/haetty-update/tests/update.rs`

The update's cases against a local HTTPS release server (stage PU, U6): each checks what the updater does and that the installed layout (the version folders and the link) did not change unless the case installs.

```text
cargo test -p haetty-update --features test-support
```

- Needs the `test-support` feature (the test key, the test CA).
- The release is this platform's: a `.tar.gz` holding `haetty` (a sh script that prints the commit like `haetty --version`) on Unix, a `.zip` holding `haetty.exe` (`haetty_testkit::fake::printing_exe`) on Windows. The client is each platform's own (rustls; Schannel on Windows) and trusts the test CA.
- Checks:
  - only the release's files were asked for, with haetty's User-Agent only (the server's log of paths);
  - every refusal (a case, what to break) ends in an error or "not newer", with the layout unchanged;
  - a larger asset cut once after 5000 bytes resumes; a slow server (3 s wait, client gives up after 1 s); no server (a closed port fails at once); plain http and other hosts refused before any connection;
  - disk full (Unix: the download's file is `/dev/full`); read-only versions folder (form d) refused before anything is written;
  - a dev instance and a cargo build are never updated;
  - the single-file form (b): the executable replaced, the old one beside it; a new version that reports another commit is refused before anything is replaced.
- `read_only` makes a folder not writable (mode 0555; on Windows an entry denying everyone to add files or folders) or writable again.

### `crates/haetty-update/Cargo.toml`

- Feature `test-support`: tests only, never in a shipped build. It holds the archive writers, the test signing key and its
  trust, the test CA (`HAETTY_UPDATE_TEST_ROOT`) and the fake release server. `tests/update.rs` checks that a dist binary
  holds none of it. The server is rustls on both platforms; on Windows rustls (with ring) is in the graph only through
  this feature.
- The tests always run with the test key and server: the dev-dependency on the crate itself enables `test-support`
  (`cargo test` in the gate and `check-range` too).
- `miniz_oxide` is already in the binary (the PNG encoder's inflate): gzip and zip without an archive crate.
- `minisign-verify`: minisign signatures (ed25519, prehashed), pure Rust, verify only.
- HTTP (U0, `docs/history/2026-11-16-pu-update.md`): one client, ureq 3, on each platform's smallest TLS that adds no
  library. Linux: rustls on ring with the system trust store. Windows: the system's Schannel (`native-tls`).
