# The two long Windows runs keep their output outside the indexed folders (2027-01-01)

Branch `windows/2027-01-01-night-out-dir`, on `b11d786f`, because the guard functions it builds on are not on `main` yet.
Scripts and documents only. The person's choice of 2027-01-01 (item 196): `C:\haetty-night`, and a refusal of an
`-OutDir` below `C:\Users`.

## Why

`overnight-soak.ps1` makes a checkout of its own in its output folder (`git worktree add --detach`, removed at the end)
and keeps the build there. The default was `%PUBLIC%\haetty-overnight`, in a folder where Windows Search adds a rule for
every git repository and keeps it (`2027-01-01-test-root.md`). `windows-catchup.ps1` had `%PUBLIC%\haetty-catchup`; it
makes no checkout there and goes along, so that both are in one place.

## What changed

- `Get-HaettyOutDir` in `scripts/test-guard.ps1`: the given `-OutDir`, or `%SystemDrive%\haetty-night\haetty-overnight`
  and `...\haetty-catchup`. A folder in `%SystemDrive%\Users` or `%PUBLIC%` is refused before anything is made.
- The scripts make the folder at their first run.
- A command that gives `-OutDir "$env:PUBLIC\..."`, as older records have it, is refused now.

## Left as it was

- The old output in `%PUBLIC%` (seven folders, about 780 MB: programs and result files, no checkout) was neither moved
  nor removed by this change. Later the same day their `bin` folders (programs, about 780 MB) were removed by another
  session after the person's approval (item 198). The result files and logs (about 1 MB) stay, by the person's word.
- `%PUBLIC%\haetty-heavy`: lock files that older and newer branches must share, and no repository.

## Known limits

- The refusal compares names, as the guard of the test folder does. A path that reaches the same place by another name,
  such as `\\localhost\C$\Users\x` or the link `C:\Documents and Settings\x`, is not seen. Not fixed; the lowest grade.
- The new folder holds no programs yet, so the first run of `windows-catchup.ps1` must be without `-NoBuild`.

## Checks (Windows)

- The guard's self-test, once, in PowerShell 7 and Windows PowerShell 5.1: 166 passed, 0 failed. Seven output folders in
  each: the default, a full and a relative one, and four refused. All are made-up folders inside the self-test's own.
- Not run: the two scripts themselves. They are night runs that send keys to the desktop. Both were parsed, and the
  function that chooses the folder is covered by the self-test.
- That no rule is added for the new folder is read from Windows Search's rules, as for `C:\haetty-test`, not measured.
