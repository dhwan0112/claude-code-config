# The default engine is native; a setting for the shell of a new tab (2026-12-20)

The person's words, 2026-12-20, verbatim: "다음 기능 추가해 주세요: 새 탭에서 여는 기본 셸(터미널)을 설정으로 고를 수 있게 해 주세요. 엔진은 네이티브를 기본값으로 하고, Windows는 기본 셸을 powershell로 해 주세요(Windows엔 zsh가 없음). Linux·macOS는 지금처럼 사용자 로그인 셸을 기본으로 두되 설정으로 바꿀 수 있게. 공용 부분은 main에서, Windows 전용 부분은 windows/<date>-<stage> 가지로 나누고, 설정 이름·기본값·탭 복원과의 관계는 결정 기록에 남겨 주세요. stable 교체·태그·릴리스는 하지 말고, 끝나면 짧게 보고해 주세요. 커밋은 내 명의만, Co-Authored-By 없이, 코드 주석 금지."

Two changes on `main` (the common part), one commit each; the Windows part waits for a `windows/<date>-<stage>` branch.

## 1. The engine default

- `engine` is `native` by default (config, `Config::default`, `EngineKind::default_kind`, the daemon when a client names none,
  `haetty-headless`, `SessionConfig::new`). `engine = ghostty` selects libghostty-vt as before; a build without libghostty
  runs native either way (the note is unchanged).
- The settings table lists `native` first and the settings panel marks a value other than `native` with the changed dot.
  The special case that made the panel's default depend on the build is gone.
- Reference frames and `docs/design/01` are untouched. `cargo test -p haetty-core -p haetty-gui -p haetty-vt` passes with the
  new default, reference frames included: no frame differs.
- What was named `ghostty` because it was the default: `tools/candidate-check.sh` step `soak-ghostty` now sets
  `E2E_ENGINE=ghostty`; `scripts/e2e/soak.sh` labels a run without `E2E_ENGINE` `native` (its verdict applies libghostty's page
  band only to `ghostty`); `tools/overnight-soak-linux.sh` defaults to `native` and always passes the engine on.
- Coverage per engine now. Native: `run-all.sh`, the short soak (`soak-native`), the unit and integration tests (default
  engine of every test that names none), `rows.rs` and the inline-diff recordings on both engines. Ghostty: the short soak
  (`soak-ghostty`), the tests that loop over both engines (`rows.rs`, `inline_diff`, the Windows keypad test), vtdiff.
  Native has more coverage than before; ghostty has less: `run-all.sh` no longer runs on it unless `E2E_ENGINE=ghostty` is
  given, and the candidate check has no such step. Proposed, not done: a candidate-check step `run-all-ghostty`.

Not verified: `run-all.sh` and the one-hour soaks on the new default (the person's instruction limits this stage to the cheap
checks); the Windows gate on the new default.
