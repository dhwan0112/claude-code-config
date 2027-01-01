#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_GATE_INNER
haetty_guard_init HAETTY_TEST_TMP || exit 3
pass=0 fail=0
R=$HAETTY_RUN/repo
mkdir -p "$R/tools" && git -C "$R" init -q && cp "$here/check-comments.sh" "$here/comments.awk" "$R/tools/"
printf '%s\n' 'echo "$(date)" $(( 1 + 2 ))' > "$R/y.sh"
judge() {
  local want=$1 text=$2 ext=$3 got rc exp
  printf '%s\n' "$text" > "$R/x.$ext"
  bash "$R/tools/check-comments.sh" > "$HAETTY_RUN/out" 2>&1
  rc=$?
  got=$(grep -c "^x\.$ext:" "$HAETTY_RUN/out")
  exp=1; [ "$want" = 0 ] && exp=0
  if [ "$got" = "$want" ] && [ $rc = $exp ]; then
    pass=$((pass + 1)); echo "PASS $ext, $want: $(printf '%s' "$text" | head -1)"
  else
    fail=$((fail + 1)); echo "FAIL $ext, want $want, got $got (exit $rc): $text"; cat "$HAETTY_RUN/out"
  fi
  rm -f "$R/x.$ext"
}
judge 1 'fn f() {} // after code' rs
judge 1 '/// a doc comment' rs
judge 1 '//! a module doc comment' rs
judge 1 '#[doc = "a doc attribute"]' rs
judge 1 '#![doc = "an inner doc attribute"]' rs
judge 1 'let x = /* inline */ 1;' rs
judge 3 $'/* one\n   /* nested */\n   three */\nfn f() {}' rs
judge 0 'let s = "// not a comment /* nor this */";' rs
judge 0 'let s = r#"a "quoted" // inside a raw string"#;' rs
judge 0 $'let s = "first line\n// still the string";' rs
judge 0 "let q = '\"'; let s = \"// x\";" rs
judge 0 "let q = '\\''; let s = \"// x\";" rs
judge 0 "fn f<'a>(x: &'a str) -> &'a str { let _ = \"//\"; x }" rs
judge 0 "let c = 'é'; let s = \"//\";" rs
judge 0 'let r#type = 1; let s = "//";' rs
judge 0 $'// SAFETY: the pointer is valid.\nunsafe { f() }' rs
judge 0 $'// SAFETY: the handle is ours;\n// it is closed before returning.\nunsafe { f() }' rs
judge 1 $'// SAFETY: the pointer is valid.\nunsafe { f() }\n// an ordinary comment' rs
judge 0 $'#!/usr/bin/env bash\necho hi' sh
judge 1 '# a comment' sh
judge 1 'echo hi   # after code' sh
judge 1 '  # indented' sh
judge 0 'echo $# ${#a} "#" '"'#'"' a#b ${x#y} ${x##*/} $((16#ff))' sh
judge 0 $'cat <<EOF\n# data, not a comment\nEOF' sh
judge 0 $'cat <<-\'EOF\'\n\t# data\n\tEOF' sh
judge 1 $'cat <<EOF\n# data\nEOF\n# after the heredoc' sh
judge 1 'echo "$(grep -o '"'"'a[^"]*'"'"' f)" # after a quote in a command substitution' sh
judge 0 'echo "$(printf "%s" "#")"' sh
judge 0 'x=$(( 1 << 2 )); echo "#"' sh
judge 0 "echo \$'it\\'s # not a comment'" sh
judge 1 '# zsh too' zsh
judge 1 '# a comment' ps1
judge 1 '$a = 1   # after code' ps1
judge 2 $'<# help\n#>' ps1
judge 1 'Get-Item x <# inline #> | Out-Null' ps1
judge 0 '#Requires -Version 7' ps1
judge 0 "Write-Host '#' \"#\" 'it''s # in' \"a\`\"#b\"" ps1
judge 0 $'$t = @\'\n# inside a here-string\n\'@' ps1
judge 0 $'$t = @"\n# inside a here-string\n"@' ps1
judge 0 'Write-Host a#b' ps1
judge 1 '# a comment' py
judge 1 'x = 1  # after code' py
judge 3 $'"""A module docstring\nover lines\n"""\nx = 1' py
judge 1 $'def f():\n    """A function docstring."""\n    return 1' py
judge 1 $'class C:\n    \'a bare string statement\'\n    x = 1' py
judge 0 $'x = """not a docstring\n# inside a string"""' py
judge 0 $'x = (\n    "a"\n    "b"\n)' py
judge 0 $'s = "#"; t = \'#\'; u = r"\\#"' py
judge 0 '"-".join(x)' py
judge 0 $'#!/usr/bin/env python3\nprint(1)' py
judge 1 'x = f"{a}#"  # after an f-string' py
judge 1 '# a comment' toml
judge 1 'a = 1 # after a value' toml
judge 0 $'a = "#x"\nb = \'#y\'' toml
judge 0 $'a = """\n# inside a string\n"""' toml
judge 1 'int x; // after code' c
judge 2 $'/* one\n   two */' c
judge 0 $'char *s = "// /*"; char c = \'"\';' c
judge 0 '#include <stdio.h>' c
judge 0 'let s = 1;' txt
mkdir -p "$HAETTY_RUN/plain/tools" && cp "$here/check-comments.sh" "$here/comments.awk" "$HAETTY_RUN/plain/tools/"
GIT_CEILING_DIRECTORIES=$HAETTY_RUN bash "$HAETTY_RUN/plain/tools/check-comments.sh" < /dev/null > "$HAETTY_RUN/out" 2>&1
rc=$?
if [ $rc = 2 ]; then pass=$((pass + 1)); echo "PASS exit 2 outside a git repository"; else fail=$((fail + 1)); echo "FAIL exit $rc outside a git repository"; cat "$HAETTY_RUN/out"; fi
echo "TOTAL check-comments: $pass passed, $fail failed"
exit $((fail > 0))
