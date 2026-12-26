# 2026-12-27: tab widths (stage TABW) on Windows

Branch `windows/2026-12-27-tabwidth` from `origin/haetty/tabwidth` `700fae9`; documents only, no code changed. The
person asked this session to look at the state of the haetty work and take part in it; it took HANDOFF's PW line
"TABW". The list of what Windows must check is in [2026-12-26-tabwidth.md](2026-12-26-tabwidth.md).

Two sessions shared the check. This one ran the unit tests, the drawn scenes, the frame candidates and the light gate.
Another one ran the live part and the comparison with `main` in a worktree of its own; its results are quoted below as
it reported them and were not run again here.

## Results

| Check | Result |
|---|---|
| `cargo test -p haetty-gui --bin haetty --no-fail-fast` on `700fae9` | 809 passed, 3 failed, 13 ignored |
| `reftest::reference_frames` | 58 frames identical, 12 differ (tab row), 24 have no Windows reference |
| `update_tab_width_dumps` (30 pictures with Windows' fonts), 7 looked at | as designed, see "Hangul" |
| `tools/gate.ps1 -Light -NoTest` | `GATE fail=0` |
| `git merge-tree` with `origin/main` `bec3449` and with `origin/windows/agy-hangul-render` `2cbf881` | no text conflict; the merged trees were not built or tested |

Release `haetty.exe`, stripped: 15,840,768 bytes. The runs were not elevated, in a heavy slot, at below-normal
priority with 2 jobs. The other packages' tests were not run, since this branch changes no code.

The three failing tests:

- `gitrepos::tests::real_repositories_their_worktree_and_a_folder_that_is_not_one` (a `\\?\` prefix) and
  `gitscreen::tests::a_worktree_is_added_at_the_computed_path_and_removed_after_a_confirmation` (mixed separators):
  not from TABW. The other session saw both fail on `main` `bec3449` too. `windows/2026-12-24-wincheck` (not merged)
  has fixes for these two tests.
- `reftest::reference_frames`: partly from TABW, the 12 frames below. The 24 frames without a Windows reference are
  missing on `main` as well.

## Hangul and long names

Drawn with this PC's fonts (Cascadia Mono, Hangul from Malgun Gothic):

- The active tab `2 회귀 시험 정리와 탭 폭 자동 조절 설계 검토` is 46 cells wide: 17 syllables of two cells, 8 spaces, the
  number and the padding. The name is whole at that width; with a maximum of 40 it is cut with `…` at a cell border.
- Names are cut with `…` only when the row is short or the maximum is reached: 14 tabs in 100 columns, 48 columns, a
  folded pane. No glyph overlaps the next tab.
- Two bold syllables of that name, 조 and 검, have thin strokes. That is the bold Hangul defect that
  `windows/agy-hangul-render` works on, not the tab widths.

## Reference frames: candidates only

The candidates were written to a scratch folder with `HAETTY_REFERENCE_DIR` and `HAETTY_UPDATE_REFERENCE=1`;
`fonts.txt` came out the same, and no reference file in the repository changed.

- **Changed, 12:** `tabs`, `integrated-tabs`, `ssh-tab-lost`, `remote-tab-lost`, `remote-tab-asks`, `remote-tab-ts`,
  `remote-tab-refused`, `remote-tab-update`, `remote-tab-sidebar`, `processes-list`, `processes-sidebar`, and
  `tabs-console-host`, a scene only Windows has. In each one only pixel rows 7 to 25 differ, the tab row.
- **Of the 20 scenes approved for Linux, 11 are in that list.** The other 9 have no Windows reference yet:
  `panes-two`, `panes-rows` and `panes-narrow`, each in the default theme, `haetty-classic` and
  `ibm-5153-cga-black`. They belong to MV1's Windows frames.
- **Without a Windows reference and not TABW's:** 12 `git-*` scenes and 12 `panes-*` scenes (the 9 above and the three
  `panes-empty`).

The approval of 2026-12-26 names the 20 Linux frames, so the 12 Windows frames wait for the person's own approval.
The Windows reftest fails on them until then.

## The live part, as the other session reported it

On a desktop of its own, in an isolated instance, with window messages posted to the test window:

- As designed: automatic widths (Hangul 46 cells, a long name capped at 60), `--tab-max-width 40` and `80`, a drag,
  the double press, the resize cursor, a saved width restored after closing, a width below 6 read as automatic.
- **Defect candidate in shared code:** a width set by the mouse reaches `last.tsv` only at the next save (a tab opened,
  selected or renamed, a title change, the window closed). A window that ended without closing lost it:
  `tab_resize_end` and `step_tab_width` in `app_tabs.rs` do not call `save_last`. It affects Linux too and was passed
  to kramers' sessions; it is not fixed here.
- Windows has no integrated title bar (`Decorations::effective` makes it native), so the title-bar items of the list
  cannot occur.

## Not run

- Real mouse and keys, the settings panel, the palette's three width actions, the grips of two panes, a drag that
  leaves the window or loses the focus.
- The width staying the same while a program changes its title: covered by unit tests only.
- A display scale other than 100 %.

## Choices made

- **No code change.** The two Git failures have fixes on another branch, and the save defect is in code that
  kramers' branch is merging now; a second fix here would collide with both.
- **No reference frame committed**, for the reason above.
