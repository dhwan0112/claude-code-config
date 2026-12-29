#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
W=$HAETTY_RUN/rinstwin; haetty_guard $W; rm -rf $W
mkdir -p $W/xrt $W/bin $W/home $W/state $W/cfg $W/srv $W/pack $W/fake
chmod 700 $W/xrt
export RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup} CARGO_HOME=${CARGO_HOME:-$HOME/.cargo} ZIG_GLOBAL_CACHE_DIR=${ZIG_GLOBAL_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/zig}
haetty_claude_isolated
export HAETTY_INSTANCE=dev HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt HOME=$W/home
export PATH=$W/bin:$PATH SHELL=/bin/sh ENV='' FAKE_WIN_STATE=$W/fake
export HAETTY_UPDATE_TEST_ROOT=$REPO/crates/haetty-update/tests/TEST-ONLY-ca.pem
unset SSH_AUTH_SOCK SSH_AGENT_PID SSH_ASKPASS SSH_ASKPASS_REQUIRE HAETTY_SSH_CONFIG
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }

VER=0.90.1 COMMIT=bbbbbbbbbbbb0000000000000000000000000000
T=${CARGO_TARGET_DIR:-$REPO/target}-r5inst
( cd "$REPO" && HAETTY_BUILD_VERSION=$VER HAETTY_BUILD_COMMIT=$COMMIT CARGO_TARGET_DIR=$T \
    cargo build -q --release -p haetty-gui --features update-test 2>&1 | tail -3 )
TB=$T/release/haetty
[ -x $TB ] || { echo "FAIL build of the test haetty"; echo "TOTAL remoteinstallwin: 0 passed, 1 failed"; exit 1; }
( cd "$REPO" && cargo build -q --example fake_release_server -p haetty-update 2>&1 | tail -3 )
SRVBIN=${CARGO_TARGET_DIR:-$REPO/target}/debug/examples/fake_release_server

printf 'MZ fake haetty.exe\n' > $W/pack/haetty.exe
printf 'MZ fake haetty-headless.exe\n' > $W/pack/haetty-headless.exe
echo MIT > $W/pack/LICENSE
ZIP=$W/srv/haetty-$VER-x86_64-windows.zip
python3 -I - "$W/pack" "$ZIP" <<'PY'
import sys, zipfile
src, dst = sys.argv[1], sys.argv[2]
with zipfile.ZipFile(dst, "w", zipfile.ZIP_STORED) as z:
    for n in ["haetty.exe", "haetty-headless.exe", "LICENSE"]:
        i = zipfile.ZipInfo(n, (2026, 12, 29, 0, 0, 0))
        with open(f"{src}/{n}", "rb") as f:
            z.writestr(i, f.read())
PY
printf '### Fixed\n- release\n' > $W/notes.md
$TB release-manifest --version $VER --commit $COMMIT --built 2026-12-29T00:00:00Z --protocol 27 --notes $W/notes.md \
  --asset "x86_64-windows=$ZIP:haetty.exe,haetty-headless.exe,LICENSE" > $W/srv/manifest.json
$SRVBIN $W/srv > $W/srv.log 2>&1 & SRV=$!
for _ in $(seq 50); do [ -s $W/srv/port ] && break; sleep 0.1; done
SPORT=$(cat $W/srv/port)
cat > $W/cfg/config <<EOF
update-url = https://localhost:$SPORT/r
ssh-host.test-w.daemon = yes
ssh-host.test-w.shell = cmd
ssh-host.test-ps.daemon = yes
ssh-host.test-ps.shell = powershell
ssh-host.test-p.daemon = yes
ssh-host.test-n.daemon = no
ssh-host.test-n.shell = cmd
EOF
printf '#!/bin/sh\nexec python3 -I %s/fake-win-ssh.py "$@"\n' "$E2E" > $W/bin/ssh; chmod +x $W/bin/ssh

ROOT=$W/fake/LocalAppData/Programs/haetty NAME=$VER-bbbbbbbbbbbb
conf() { if [ $# -gt 0 ]; then printf '%s\n' "$1"; else echo '{}'; fi > $W/fake/conf.json; }
inst() { "$TB" remote install "$@" 2>&1; }
copied() { ls -A $ROOT 2>/dev/null | tr '\n' ' '; }
calls() { ls $W/fake/in 2>/dev/null | wc -l; }
steps() { python3 -I -c 'import json,sys,os
d=sys.argv[1]
print(" ".join(json.load(open(os.path.join(d,f)))["step"] for f in sorted(os.listdir(d))[int(sys.argv[2]):]))' $W/fake/in "${1:-0}"; }
cmds_ok() { python3 -I -c 'import json,sys,os,re
d=sys.argv[1]; bad=[]
for f in sorted(os.listdir(d)):
    j=json.load(open(os.path.join(d,f))); a=j["args"]
    if j["step"]=="resolve": continue
    head=a[:a.index("--")]
    if any(x in ("-A","-L","-R","-D","-o","-t") or x.startswith("-o") for x in head): bad.append(f+" options")
    c=a[a.index("--")+2]
    if j["step"]!="posix" and (not re.fullmatch(r"powershell -NoProfile -NonInteractive -EncodedCommand [A-Za-z0-9+/=]+", c) or len(c)>=8191): bad.append(f+" "+j["step"])
print(" ".join(bad)); sys.exit(1 if bad else 0)' $W/fake/in; }
code() { "$TB" remote install "$@" < /dev/null > /dev/null 2>&1; echo $?; }

conf
N0=$(calls)
OUT=$(printf '\n' | inst test-w)
echo "$OUT" | grep -q "host:    test-w (Windows x86_64, build 22631)" && echo "$OUT" | grep -qF "into:    %LOCALAPPDATA%\\Programs\\haetty\\$NAME\\" && ok "the plan names the Windows host, its build and the folder before Enter" || bad "plan" "$OUT"
echo "$OUT" | grep -q "No elevation; no daemon on test-w is stopped; PATH, the Start menu and the registry are not touched." && echo "$OUT" | grep -q "no Credential Manager, no network shares" && ok "the plan says what stays untouched and what a daemon started over ssh lacks" || bad "plan lines" "$OUT"
echo "$OUT" | grep -q "administrator" && bad "admin line" "$OUT" || ok "no administrator line for a standard account"
[ "$(steps "$N0")" = "resolve probe exists prepare put put put put sums finish link" ] && ok "the steps run in order: probe, check, folder, four files, hashes, finish, link" || bad "order" "$(steps "$N0")"
[ -d $ROOT/$NAME ] && ok "the folder $NAME is in the fake %LOCALAPPDATA%\\Programs\\haetty" || bad "folder" "$OUT / $(copied)"
S1=$(cd $W/pack && sha256sum haetty.exe haetty-headless.exe LICENSE)
S2=$(cd $ROOT/$NAME 2>/dev/null && sha256sum haetty.exe haetty-headless.exe LICENSE)
[ -n "$S1" ] && [ "$S1" = "$S2" ] && ok "every file's sha256 there equals the release's" || bad "sha" "$S1 / $S2"
[ "$(stat -c %a $ROOT/$NAME/haetty.exe $ROOT/$NAME/INSTALLED | sort -u)" = 444 ] && ok "the files are read-only, as the layout leaves them" || bad "read-only" "$(stat -c '%n %a' $ROOT/$NAME/*)"
grep -q "^version=$NAME$" $ROOT/$NAME/INSTALLED && grep -q "^commit=$COMMIT$" $ROOT/$NAME/INSTALLED && grep -q "^source=remote-install$" $ROOT/$NAME/INSTALLED && ok "INSTALLED is written like the layout's" || bad "installed" "$(cat $ROOT/$NAME/INSTALLED 2>&1)"
[ "$(readlink $ROOT/current)" = "$NAME" ] && echo "$OUT" | grep -qF "test-w: %LOCALAPPDATA%\\Programs\\haetty\\current now points at $NAME" && ok "no current was there: current now points at the new folder" || bad "link" "$(readlink $ROOT/current) / $OUT"
[ "$(copied)" = "$NAME current " ] && ok "nothing else is in the folder: no .partial left" || bad "extra" "$(copied)"
[ "$(find $W/fake/LocalAppData -mindepth 1 -maxdepth 2 | sort | tr '\n' ' ')" = "$W/fake/LocalAppData/Programs $W/fake/LocalAppData/Programs/haetty " ] && ok "nothing outside %LOCALAPPDATA%\\Programs\\haetty was made" || bad "outside" "$(find $W/fake/LocalAppData -maxdepth 2)"
echo "$OUT" | grep -qiE "powershell|EncodedCommand|ssh -|haettyStep|LiteralPath" && bad "output" "a command line is shown" || ok "the output shows no command line"
CK=$(cmds_ok) && ok "every step is one powershell -EncodedCommand under 8191 characters; no ssh option of haetty's own" || bad "commands" "$CK"

rm $ROOT/current; ln -s 0.1.0-aaaaaaaaaaaa $ROOT/current
OUT=$(printf '\n' | inst test-ps)
[ "$(readlink $ROOT/current)" = 0.1.0-aaaaaaaaaaaa ] && echo "$OUT" | grep -q -- "--activate" && ok "shell = powershell: another version's current stays; the hint names --activate" || bad "kept" "$(readlink $ROOT/current) / $OUT"
echo "$OUT" | grep -q "exists already: left alone" && ok "the existing folder is left alone and said so" || bad "exists" "$OUT"
OUT=$(printf '\n' | inst test-w --activate)
[ "$(readlink $ROOT/current)" = "$NAME" ] && echo "$OUT" | grep -q "the Start menu's haetty on test-w starts this version" && ok "--activate swaps the junction, and the plan said the Start menu follows" || bad "activate" "$(readlink $ROOT/current) / $OUT"
rm $ROOT/current; mkdir $ROOT/current; touch $ROOT/current/mine
OUT=$(printf '\n' | inst test-w --activate); C=$?
[ -d $ROOT/current ] && [ ! -L $ROOT/current ] && [ -e $ROOT/current/mine ] && echo "$OUT" | grep -q "is a folder, not a junction: not touched" && ok "a real folder named current is not touched, even with --activate" || bad "folder" "$C / $OUT"
rm -rf $ROOT/current

chmod -R u+w $ROOT; rm -rf $ROOT
conf '{"flip": "haetty.exe"}'
OUT=$(printf '\n' | inst test-w)
echo "$OUT" | grep -q "haetty.exe does not match its sha256 after the copy" && [ -z "$(copied)" ] && ok "a file changed in transit is refused and its .partial folder removed" || bad "flip" "$OUT / $(copied)"

for case in '{"arch": "ARM64"}|Windows on ARM64: only x86_64' '{"build": 17134}|Windows build 17134: haetty needs build 17763' '{"localappdata": false}|LOCALAPPDATA is not set' '{"os": "Unix"}|did not answer as Windows'; do
  conf "${case%%|*}"; want=${case#*|}
  OUT=$(printf '\n' | inst test-w); C=$(code test-w)
  echo "$OUT" | grep -q "$want" && ! echo "$OUT" | grep -q "Enter installs" && [ -z "$(copied)" ] && [ "$C" = 2 ] && ok "refused before the plan (exit 2): $want" || bad "refusal $want" "$C / $OUT / $(copied)"
done

conf '{"elevated": true}'
OUT=$(printf '\n' | inst test-w)
echo "$OUT" | grep -q "test-w: this account is an administrator: a daemon started over ssh runs elevated, and a window on test-w may not reach it while it runs." && [ -d $ROOT/$NAME ] && ok "an administrator account is installed, with the plan's line on the elevated daemon" || bad "elevated" "$OUT"
chmod -R u+w $ROOT; rm -rf $ROOT
conf

OUT=$(inst test-w < /dev/null)
echo "$OUT" | grep -q "cancelled; nothing was run on the host beyond reading its system" && [ -z "$(copied)" ] && ok "end of input instead of Enter: nothing copied" || bad "eof" "$OUT / $(copied)"
OUT=$(printf 'y\n' | inst test-w)
[ -z "$(copied)" ] && ok "a letter instead of Enter: nothing copied" || bad "letter" "$(copied)"

N1=$(calls)
OUT=$(printf '\n' | inst test-n); OUT2=$(printf '\n' | inst unknown-host)
[ "$(calls)" = "$N1" ] && echo "$OUT" | grep -q "ssh-host.test-n.daemon = yes" && echo "$OUT2" | grep -q "daemon = yes" && ok "a host without daemon = yes is refused before any ssh" || bad "daemon" "$OUT / $(calls) vs $N1"

conf '{"cmd_shell": true}'
OUT=$(printf '\n' | inst test-p); C=$(code test-p)
echo "$OUT" | grep -q "test-p: this looks like Windows' OpenSSH: set ssh-host.test-p.shell = cmd (or powershell) in the config file" && [ "$C" = 2 ] && [ -z "$(copied)" ] && ok "shell = posix on a cmd host: the error names the setting (exit 2)" || bad "hint" "$C / $OUT"

conf '{"ps51": true}'
OUT=$(printf '\n' | inst test-p); C=$(code test-p)
echo "$OUT" | grep -q "test-p: this looks like Windows' OpenSSH: set ssh-host.test-p.shell" && [ "$C" = 2 ] && ok "shell = posix on a Windows PowerShell 5.1 host (its && parse error): the error names the setting (exit 2)" || bad "ps51" "$C / $OUT"
conf '{"ko_cmd": true}'
OUT=$(printf '\n' | inst test-p); C=$(code test-p)
echo "$OUT" | grep -q "uname -sm failed (exit 255)" && echo "$OUT" | grep -q "if test-p is Windows with its own OpenSSH, set ssh-host.test-p.shell = cmd (or powershell)" && [ "$C" = 1 ] && [ -z "$(copied)" ] && ok "a Korean cmd's answer (exit 255, CP949) still names the setting (exit 1)" || bad "ko" "$C / $OUT"

conf '{"ssh_down": true}'
OUT=$(printf '\n' | inst test-p)
echo "$OUT" | grep -q "uname -sm failed (exit 255): ssh: connect to host 127.0.0.1 port 22: Connection refused" && ! echo "$OUT" | grep -q "Windows" && ok "ssh's own failure (exit 255, its own words) gets no Windows hint" || bad "ssh down" "$OUT"

conf
mkdir -p $ROOT; ln -s gone $ROOT/current.new.999999999; ln -s mine $ROOT/current.new.$$
printf '\n' | inst test-w > /dev/null
[ ! -L $ROOT/current.new.999999999 ] && [ -L $ROOT/current.new.$$ ] && ok "a current.new.<pid> of a run that has ended goes at the next link step; one of a live process stays" || bad "stale current.new" "$(ls -A $ROOT)"
rm -f $ROOT/current.new.$$; chmod -R u+w $ROOT; rm -rf $ROOT

conf '{"ko_err_on": "prepare"}'
OUT=$(printf '\n' | inst test-w)
WANT=$(printf "'C:\\\\Users\\\\\xea\xb9\x80\\\\haetty' \xea\xb2\xbd\xeb\xa1\x9c\xec\x97\x90 \xeb\x8c\x80\xed\x95\x9c \xec\x95\xa1\xec\x84\xb8\xec\x8a\xa4\xea\xb0\x80 \xea\xb1\xb0\xeb\xb6\x80\xeb\x90\x98\xec\x97\x88\xec\x8a\xb5\xeb\x8b\x88\xeb\x8b\xa4.")
echo "$OUT" | grep -qF "test-w: making the folder failed (exit 1): $WANT" && ok "a Korean error from a CP949 console comes whole (the scripts ask for UTF-8 first)" || bad "cp949" "$OUT"

conf '{"clixml_on": "prepare"}'
OUT=$(printf '\n' | inst test-w)
echo "$OUT" | grep -q "test-w: making the folder failed (exit 1): Access to the path 'haetty' is denied.$" && ! echo "$OUT" | grep -q "CLIXML" && ok "a PowerShell error sent as CLIXML is shown as its first line of text" || bad "clixml" "$OUT"

conf
printf '\n' | inst test-w > /dev/null
rm $ROOT/current; ln -s 0.1.0-aaaaaaaaaaaa $ROOT/current
conf '{"swap_fail": true}'
OUT=$(printf '\n' | inst test-w --activate)
[ "$(readlink $ROOT/current)" = 0.1.0-aaaaaaaaaaaa ] && echo "$OUT" | grep -q "the link failed (exit 1): Access to the path 'current.new.1' is denied." && ok "a swap that fails leaves the old current in place and says why" || bad "swap fail" "$(readlink $ROOT/current) / $OUT"
rm $ROOT/current; chmod -R u+w $ROOT; rm -rf $ROOT
conf

kill $SRV 2>/dev/null; haetty_reap 10 $SRV
[ -z "$(ls -A $W/fake/LocalAppData/Programs/haetty 2>/dev/null)" ] && ok "the run leaves the fake host as it found it" || bad "left" "$(copied)"
chmod -R u+w $W
echo "TOTAL remoteinstallwin: $P passed, $F failed"
exit $((F > 0))
