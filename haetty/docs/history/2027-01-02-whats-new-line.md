# The "What's new" line of Settings, Updates (2027-01-02)

Branch `windows/2027-01-02-whats-new-line`, on `main` `69948aed`.

The line shows the first line of the release notes that is neither empty nor a heading. In the sections of 0.11.0 to
0.14.0 that is `**Protocol N** (...`, and the marks were shown as written. `first_note` in `settings.rs` takes `**` and
backticks out and leaves every other character.

The title of a section is not in the notes (`release.sh` leaves it out), so the line still names the protocol first. What
the notes begin with is `release.sh`'s part and is not changed here.

The list that Enter opens on this line shows the notes as written, marks included; it was read in the code only and is
not changed.
