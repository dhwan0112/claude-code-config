# A release signs the candidate check's own files (2026-12-26)

Branch `haetty/WINREPRO`, after [2026-12-25-winrepro.md](2026-12-25-winrepro.md). Answers waiting item 37.

## The question (item 37, 2026-12-25)

0.12.2's candidate and release had different Windows zips. The import order was fixed (`release.sh` links the MinGW
libraries from the target folder); the other cause is Zig 0.15.2, which compiled libghostty to different objects from
run to run, even on one CPU. The choices were: (a) the release signs and uploads the zip and tarball the candidate
check built, after checking their commit and version (recommended); (b) one libghostty build per ghostty commit kept
outside the target folders; (c) leave it.

## The decision

The person's words (2026-12-26):

> 릴리스 방식은 추천하신 (a)로 정해졌습니다. 앞으로 릴리스는 후보 검사가 만든 zip과 tarball을 다시 빌드하지 않고 그대로 서명해서 올립니다.
>
> haetty/WINREPRO 가지에서 이 단계를 구현해 주세요. 서명 전에 올릴 파일이 후보 검사가 통과시킨 바로 그 파일인지(커밋과 sha256) 확인하고, 다르면 멈추게 하는 것까지 넣습니다. 시험과 문서(SELF-HOSTING.md, tools.md, 결정 기록)를 맞추고, 검사를 통과하면 이 가지에만 push합니다.
>
> 들어 있지 않은 것: main 병합, 태그, 실제 서명, 릴리스 공개, stable 교체, 이미 공개된 0.12.2 변경.

## What changed

- `tools/candidate-check.sh`: when every step passed and `OUTDIR/release/` holds exactly one Linux tarball and one
  Windows zip, it writes `OUTDIR/release/candidate-pass.txt` before the PASS line: `candidate <full commit> passed
  <UTC time>`, then the two files' `sha256sum` lines. A pass without the two files is `FAIL: release-assets`. An older
  record in the folder is removed first, so a failing check never leaves one.
- `tools/release.sh`: a tag needs `--candidate OUTDIR` and is refused without it before anything is built. With it,
  nothing is compiled; the script stops ("nothing is signed") unless the check's `steps.txt` ends in
  `CANDIDATE …: PASS`, the record names the tag's own commit in full, and both files' sha256 are the recorded ones. The
  same sha256 check runs on the copies in the output folder, after the manifest (which must name the tag's commit, the
  version and exactly those two files with those sha256), right before signing and right before the upload.
  `manifest.json` is written by the candidate's own `haetty` unpacked from the tarball; `haetty` and `haetty.exe` are
  unpacked for the TEST-ONLY check. In a Claude Code session the printed commands start with `sha256sum -c
  candidate.sha256` in the output folder. A commit with `--candidate` makes the checks and the manifest only.
- A dry run of a commit without `--candidate` builds as before (the candidate check runs it). Its notes and protocol
  number are now read with `git show` from the commit, as the release reads them.
- RULES #179; `docs/code/tools.md` (`release.sh`, `candidate-check.sh`, both self-tests); `docs/SELF-HOSTING.md`
  ("Dev → stable", "Each release"); `docs/OPERATING.md` ("Releases"); design 04 ("Releases").

## Checks

- `tools/test-release.sh`: 32 passed (11 new: a tag without `--candidate`; a tag with its candidate in and outside a
  Claude session, with fake `minisign` and `gh` that only log; a check of another commit; a zip changed after the
  check; a `steps.txt` ending in FAIL; no record; a manifest that names other bytes; a file changed after the copy; a
  commit with `--candidate`).
- `tools/test-candidate-check.sh`: 21 passed (3 new: the record of a pass; none after a failing step; `FAIL:
  release-assets` and an older record removed).
- On copies of 0.12.2's real candidate files in /var/tmp, with a pass record made for the test:
  `tools/release.sh 3303be1 --candidate … --out …` wrote a `manifest.json` byte for byte the candidate check's own
  (`677513ca…`), with the real `haetty` from the tarball.

## Not done here

No merge into `main`, no tag, no signature, no release, no stable change; 0.12.2 as published is unchanged. No real
tag was released this way yet: the first release after the merge is the first real use.
