# Stage LY9, second part: the `notes` view of the panel (2027-01-02)

Branch `windows/2027-01-02-notes-view`, on `windows/2027-01-02-tail-view` `de769c46` (not on `main` yet). design/26
§26.1.3; started under the person's item 206. No protocol change, no new dependency.

## What changed

- `panelnotes.rs` (new): the look of each line, the text of links, the wrap. `panelview.rs`: the kind and its `wrap`, as
  rows of the table. `paneldraw.rs`: the rows. `app_panel.rs`: the reader of this kind, and the rows made again when the
  panel's width changes.

## Choices made

design/26 is silent on these or leaves them open:

- `[text](target)` shows `text` only; the target is not shown. One without text stays as written, so that nothing
  disappears.
- `#`, `>` and the fences stay in view, as the emphasis marks do. Only the list mark changes.
- A heading is bold in the strong grey, whatever its level.
- Each line of the file starts a new row. The lines of a paragraph are not joined, so a file that is already wrapped
  narrower or wider than the panel shows its own breaks too.
- The next rows of a list item or a checkbox start under its text, at most half the panel in.
- A code block wraps like the rest.
- A file over 1 MiB is not shown and says so, as in a Diagram view. §26.2.2 had it cut; the same file in two views would
  then behave in two ways. §26.2.2 now says what is built.
- `+` lists, numbered lists, tables, `[text][name]` and rules are text as written.
- In a remote tab the view says `remote: not shown`, as the other file views do.

## The frames and the DESIGN text

The paragraph of DESIGN §2.1 and the six Windows frames (`panel-notes`, `panel-notes-wrapped`, three themes each) are the
commit after the one that adds the scenes. The person approved them (item 249, 2027-01-02), answering "승인" to "249
`notes` 보기의 DESIGN §2.1 문단과 Windows 기준 화면 6장(보호 영역)을 승인하시겠습니까? 링크 주소(권고: 숨김)와 1 MiB 넘는
파일(권고: 보이지 않고 알림)도 함께 골라 주세요." The choices above were shown with it. The two choices were asked with a
recommendation and not answered apart; they stay as built, which is what was recommended.

## Not done

The Linux frames, which were not part of the question. Linux, macOS and a real window were not run.
