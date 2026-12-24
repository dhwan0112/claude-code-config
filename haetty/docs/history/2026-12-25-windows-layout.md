# 2026-12-25: haetty/layout and haetty/tv2 on Windows (crate tests only)

Branch `windows/2026-12-25-layout` from `origin/haetty/layout` `5f7214d`. The Windows PC ran the four crates' tests of
both unmerged branches (`cargo test -p <crate>`, two jobs, at low priority, under the check rules of 2026-12-24: no
window, no key, no soak).

| Branch | haetty-cc | haetty-core | haetty-daemon | haetty-gui |
|---|---|---|---|---|
| `haetty/tv2` `9da25c9` | ok | ok | ok | 573 passed, 2 failed: `gitrepos` (the `\\?\` defect), `reftest` |
| `haetty/layout` `5f7214d` | ok | ok | ok | 695 passed, 5 failed: `gitrepos`, `gitscreen` (both the `\\?\` defect), `reftest`, two `panelview` |

- `gitrepos::tests::real_repositories_their_worktree_and_a_folder_that_is_not_one` and
  `gitscreen::tests::a_worktree_is_added_at_the_computed_path_and_removed_after_a_confirmation`: fixed on
  `windows/2026-12-24-wincheck` `0fdaeb9`; both branches start from a main without it.
- `reftest::reference_frames`: the Windows frames these branches lack (the Git frames of `0673752` on wincheck, the
  pane frames of waiting item 36); not a defect of the branches.
- `panelview::tests::file_paths_must_be_absolute_or_home_relative` and
  `written_views_parse_in_file_order_after_the_built_ins`: new with LY0. The tests wrote `/x/y` and
  `/home/u/todo.txt`, which on Windows have no drive and so are not absolute (`Path::is_absolute`); `ViewFile::parse`
  refuses them there, as it should, since a path rooted on "the current drive" depends on the folder haetty started
  in. Fixed in the tests only: on Windows they write `C:\x\y` and `C:\home\u\todo.txt`, and a new line checks that
  `\x\y` is refused. `docs/code/haetty-gui.md` says what absolute means on Windows. No product change.

## Checked

`cargo test -p haetty-gui --bin haetty -- panelview`: 29 passed, 0 failed; fmt and clippy clean. Light gate (`gatelight.ps1`, the light gate of 2026-12-22): `GATE fail=0` (651 s).

Not run: the layout scenes in a window (LY0 is test-only), Linux.
