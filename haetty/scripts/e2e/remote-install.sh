#!/usr/bin/env bash
# Inside xvfb.sh: `haetty remote install HOST [--activate]` (stage R5, design/14 §14.8) against an isolated sshd
# (127.0.0.1, its own keys, known_hosts and ssh config through HAETTY_SSH_CONFIG) whose logins start in a fake remote
# HOME under the run folder, with a fake `uname` first in the remote PATH. The installing haetty is a test build
# (`--features update-test`: it trusts the TEST-ONLY key and CA) that reports 0.90.1 at a known commit; a local HTTPS
# release server serves that exact release, signed. Checks: Linux x86_64 with Enter copies the files into
# ~/.local/opt/haetty/<version>-<commit>/ of the fake home (sha256 equal, INSTALLED, read-only folder) and sets the
# link; a second run over another link leaves it; --activate moves it; aarch64 and a Windows answer are refused with
# nothing copied; end of input instead of Enter copies nothing; a host without `daemon = yes` is refused before any
# ssh runs; a release of another version or commit is refused; no remote daemon was started or touched.
# Writes only in $HAETTY_RUN.
# usage: remote-install.sh
. "$(dirname "$0")/lib.sh"
SSHD=/usr/sbin/sshd
[ -x $SSHD ] || { echo "SKIP remote-install.sh: no $SSHD"; echo "TOTAL remoteinstall: 0 passed, 0 failed"; exit 0; }
W=$HAETTY_RUN/rinstall; haetty_guard $W; rm -rf $W
mkdir -p $W/xrt $W/bin $W/rbin $W/home $W/rhome/.local/bin $W/rrt $W/rstate $W/rcfg $W/state $W/cfg $W/k $W/in $W/srv $W/pack
chmod 700 $W/rrt $W/xrt $W/k
export RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup} CARGO_HOME=${CARGO_HOME:-$HOME/.cargo}
haetty_claude_isolated
export HAETTY_INSTANCE=dev HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt HOME=$W/home
export HAETTY_SSH_CONFIG=$W/ssh_config PATH=$W/bin:$PATH SHELL=/bin/sh ENV=
export HAETTY_UPDATE_TEST_ROOT=$REPO/crates/haetty-update/tests/TEST-ONLY-ca.pem
unset SSH_AUTH_SOCK SSH_AGENT_PID SSH_ASKPASS SSH_ASKPASS_REQUIRE
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
REMOTE_ENV="HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rrt/d.sock HAETTY_STATE_DIR=$W/rstate HAETTY_CONFIG_DIR=$W/rcfg XDG_RUNTIME_DIR=$W/rrt"

VER=0.90.1 COMMIT=bbbbbbbbbbbb0000000000000000000000000000
T=${CARGO_TARGET_DIR:-$REPO/target}-r5inst
( cd "$REPO" && HAETTY_BUILD_VERSION=$VER HAETTY_BUILD_COMMIT=$COMMIT CARGO_TARGET_DIR=$T \
    cargo build -q --release -p haetty-gui --features update-test 2>&1 | tail -3 )
TB=$T/release/haetty
[ -x $TB ] || { echo "FAIL build of the test haetty"; echo "TOTAL remoteinstall: 0 passed, 1 failed"; exit 1; }
( cd "$REPO" && cargo build -q --example fake_release_server -p haetty-update 2>&1 | tail -3 )
SRVBIN=${CARGO_TARGET_DIR:-$REPO/target}/debug/examples/fake_release_server

cp /bin/true $W/pack/haetty
printf '#!/bin/sh\necho "fake headless"\n' > $W/pack/haetty-headless
echo MIT > $W/pack/LICENSE
( cd $W/pack && tar --format=ustar -czf $W/srv/haetty-$VER-x86_64-linux.tar.gz haetty haetty-headless LICENSE )
printf '### Fixed\n- release\n' > $W/notes.md
$TB release-manifest --version $VER --commit $COMMIT --built 2026-12-12T00:00:00Z --protocol 27 --notes $W/notes.md \
  --asset "x86_64-linux=$W/srv/haetty-$VER-x86_64-linux.tar.gz:haetty,haetty-headless,LICENSE" > $W/srv/manifest.json
$SRVBIN $W/srv > $W/srv.log 2>&1 & SRV=$!
for _ in $(seq 50); do [ -s $W/srv/port ] && break; sleep 0.1; done
SPORT=$(cat $W/srv/port)
echo "update-url = https://localhost:$SPORT/r" > $W/cfg/config
cat >> $W/cfg/config <<EOF
ssh-host.test-r.daemon = yes
ssh-host.test-w.daemon = yes
ssh-host.test-n.daemon = no
EOF

ssh-keygen -q -t ed25519 -N '' -f $W/k/host -C test-host
ssh-keygen -q -t ed25519 -N '' -f $W/k/user -C test-user
cp $W/k/user.pub $W/k/authorized_keys
PORT=$(python3 -Ic 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
printf 'export PS1="remote\\$ "\n' > $W/rhome/.profile
printf 'cd "$HOME"\n' | tee $W/rhome/.zshenv > $W/rhome/.bashenv
cat > $W/sshd_config <<EOF
Port $PORT
ListenAddress 127.0.0.1
HostKey $W/k/host
PidFile $W/sshd.pid
AuthorizedKeysFile $W/k/authorized_keys
StrictModes no
UsePAM no
PasswordAuthentication no
KbdInteractiveAuthentication no
PubkeyAuthentication yes
PrintMotd no
PrintLastLog no
AllowTcpForwarding no
AllowAgentForwarding no
X11Forwarding no
SetEnv HOME=$W/rhome ZDOTDIR=$W/rhome BASH_ENV=$W/rhome/.bashenv SHELL=/bin/sh ENV=$W/rhome/.profile PATH=$W/rbin:/usr/bin:/bin $REMOTE_ENV
EOF
$SSHD -D -e -f $W/sshd_config >> $W/sshd.log 2>&1 & SP=$!
for _ in $(seq 50); do grep -q "Server listening" $W/sshd.log && break; sleep 0.1; done
grep -q "Server listening" $W/sshd.log && ok "isolated sshd on 127.0.0.1:$PORT (pid $SP)" || { bad "sshd" "$(tail -3 $W/sshd.log)"; echo "TOTAL remoteinstall: $P passed, $F failed"; exit 1; }
printf '[127.0.0.1]:%s %s\n' "$PORT" "$(cut -d' ' -f1,2 $W/k/host.pub)" > $W/known_hosts
cat > $W/ssh_config <<EOF
Host test-r test-w test-n
  HostName 127.0.0.1
  Port $PORT
  IdentityFile $W/k/user
Host *
  IdentitiesOnly yes
  UserKnownHostsFile $W/known_hosts
  GlobalKnownHostsFile /dev/null
  StrictHostKeyChecking yes
  BatchMode yes
  ControlMaster no
  ControlPath none
EOF
REAL_SSH=$(command -v ssh)
printf '#!/bin/sh\nprintf "%%s\\n" "$@" > %s/in/$$.args\nexec %s "$@"\n' "$W" "$REAL_SSH" > $W/bin/ssh; chmod +x $W/bin/ssh
printf '#!/bin/sh\ncat %s/uname-answer\n' "$W" > $W/rbin/uname; chmod +x $W/rbin/uname
echo "Linux x86_64" > $W/uname-answer
printf '#!/bin/sh\ncat %s/getconf-answer\n' "$W" > $W/rbin/getconf; chmod +x $W/rbin/getconf
echo "glibc 99.0" > $W/getconf-answer

OPTD=$W/rhome/.local/opt/haetty NAME=$VER-bbbbbbbbbbbb LINK=$W/rhome/.local/bin/haetty
inst() { "$TB" remote install "$@" 2>&1; }
copied() { ls $OPTD 2>/dev/null | tr '\n' ' '; }
nargs() { ls $W/in 2>/dev/null | wc -l; }
rsock() { find $W/rrt $W/rstate -mindepth 1 | wc -l; }

# 1. Linux x86_64, Enter: the copy, the sha256, INSTALLED, the link.
OUT=$(printf '\n' | inst test-r)
echo "$OUT" | grep -qE "glibc:   host 99\.0, needs [0-9.]+" && ok "the plan shows the host's and the needed glibc" || bad "glibc line" "$OUT"
echo "$OUT" | grep -q "release: $NAME" && echo "$OUT" | grep -q "into:    ~/.local/opt/haetty/$NAME/" && ok "the plan names the release and the folder before Enter" || bad "plan" "$OUT"
[ -d $OPTD/$NAME ] && ok "the folder $NAME is in the fake remote home" || bad "folder" "$OUT"
S1=$(cd $W/pack && sha256sum haetty haetty-headless LICENSE)
S2=$(cd $OPTD/$NAME 2>/dev/null && sha256sum haetty haetty-headless LICENSE)
[ -n "$S1" ] && [ "$S1" = "$S2" ] && ok "every file's sha256 on the remote equals the release's" || bad "sha" "$S1 / $S2"
[ -x $OPTD/$NAME/haetty ] && [ "$(stat -c %a $OPTD/$NAME)" = 555 ] && [ "$(stat -c %a $OPTD/$NAME/haetty)" = 555 ] && ok "the files are executable and the folder read-only, as the layout leaves them" || bad "modes" "$(stat -c '%n %a' $OPTD/$NAME $OPTD/$NAME/*)"
grep -q "^version=$NAME$" $OPTD/$NAME/INSTALLED && grep -q "^commit=$COMMIT$" $OPTD/$NAME/INSTALLED && grep -q "^source=remote-install$" $OPTD/$NAME/INSTALLED && ok "INSTALLED is written like the layout's" || bad "installed" "$(cat $OPTD/$NAME/INSTALLED 2>&1)"
[ "$(readlink $LINK)" = "$OPTD/$NAME/haetty" ] && ok "no haetty was linked: ~/.local/bin/haetty now points into the folder" || bad "link" "$(readlink $LINK)"
ls -A $OPTD | grep -q '\.part' && bad "part" "$(copied)" || ok "no .part folder is left"
echo "$OUT" | grep -q "ssh " && bad "output" "the output shows an ssh command line" || ok "the output shows no ssh command line"
A=$(for f in $W/in/*.args; do sed '/^--$/q' $f; done | tr '\n' ' ')
echo "$A" | grep -qE -- '(^| )-(A|L|R|D|o)( |$)' && bad "ssh options" "$A" || ok "no ssh option of haetty's own; no forwarding"

# 2. The folder exists, the link is another one: left alone without --activate, moved with it.
rm -f $LINK; ln -s /bin/true $LINK
OUT=$(printf '\n' | inst test-r)
[ "$(readlink $LINK)" = /bin/true ] && echo "$OUT" | grep -q -- "--activate" && ok "an existing other link stays; the hint names --activate" || bad "kept" "$(readlink $LINK) / $OUT"
echo "$OUT" | grep -q "exists already: left alone" && ok "the existing folder is left alone and said so" || bad "exists" "$OUT"
OUT=$(printf '\n' | inst test-r --activate)
[ "$(readlink $LINK)" = "$OPTD/$NAME/haetty" ] && ok "--activate moved the link" || bad "activate" "$(readlink $LINK) / $OUT"
rm -f $LINK; printf 'not a link\n' > $LINK
printf '\n' | inst test-r > /dev/null
[ -f $LINK ] && [ ! -L $LINK ] && ok "a plain file where the link goes is left alone too" || bad "file" "$(ls -l $LINK)"
rm -f $LINK

# 3. Refusals: nothing is copied.
chmod -R u+w $OPTD; rm -rf $OPTD; N0=$(nargs)
echo "Linux aarch64" > $W/uname-answer
OUT=$(printf '\n' | inst test-r)
echo "$OUT" | grep -q "aarch64: only Linux x86_64" && [ -z "$(copied)" ] && ok "aarch64 is refused with its reason; nothing copied" || bad "aarch64" "$OUT / $(copied)"
echo "MINGW64_NT-10.0 x86_64" > $W/uname-answer
OUT=$(printf '\n' | inst test-r)
echo "$OUT" | grep -q "a Windows remote: not yet (PW)" && [ -z "$(copied)" ] && ok "a Windows answer is refused as not yet (PW)" || bad "windows" "$OUT"
echo "Linux x86_64" > $W/uname-answer

# 3b. A host whose glibc is older than the binary needs: refused before the plan's Enter, nothing copied.
echo "glibc 2.1" > $W/getconf-answer
OUT=$(printf '\n' | inst test-r)
echo "$OUT" | grep -qE "^test-r: glibc 2\.1 on the host, this haetty needs [0-9.]+: nothing is installed$" && ! echo "$OUT" | grep -q "Enter installs" && [ -z "$(copied)" ] && [ ! -e $LINK ] && ok "an old glibc is refused before the plan; nothing copied" || bad "old glibc" "$OUT / $(copied)"
printf '#!/bin/sh\nexit 1\n' > $W/rbin/getconf
printf '#!/bin/sh\necho "musl libc (x86_64)" >&2\nexit 1\n' > $W/rbin/ldd; chmod +x $W/rbin/ldd
OUT=$(printf '\n' | inst test-r)
echo "$OUT" | grep -q "no glibc found on the host" && [ -z "$(copied)" ] && ok "a musl answer is refused; nothing copied" || bad "musl" "$OUT / $(copied)"
rm -f $W/rbin/ldd
printf '#!/bin/sh\ncat %s/getconf-answer\n' "$W" > $W/rbin/getconf
echo "glibc 99.0" > $W/getconf-answer

# 4. Not Enter: nothing copied. End of input, a letter, a space.
OUT=$(inst test-r < /dev/null)
echo "$OUT" | grep -q "cancelled" && [ -z "$(copied)" ] && [ ! -e $LINK ] && ok "end of input instead of Enter: nothing copied, no link" || bad "eof" "$OUT / $(copied)"
OUT=$(printf 'y\n' | inst test-r)
[ -z "$(copied)" ] && ok "a letter instead of Enter: nothing copied" || bad "letter" "$(copied)"
OUT=$(printf ' \n' | inst test-r)
[ -z "$(copied)" ] && ok "a space and Enter: nothing copied" || bad "space" "$(copied)"

# 5. A host without daemon = yes (and one with daemon = no): refused before any ssh runs.
N1=$(nargs)
OUT=$(printf '\n' | inst test-n); OUT2=$(printf '\n' | inst unknown-host)
[ "$(nargs)" = "$N1" ] && echo "$OUT" | grep -q "ssh-host.test-n.daemon = yes" && echo "$OUT2" | grep -q "daemon = yes" && ok "a host without daemon = yes is refused before any ssh" || bad "daemon" "$OUT / $(nargs) vs $N1"

# 6. A release of another commit, and another version: refused after uname, nothing copied.
sed -i "s/$COMMIT/cccccccccccc0000000000000000000000000000/" $W/srv/manifest.json; touch $W/srv/reload; sleep 0.8
OUT=$(printf '\n' | inst test-r)
echo "$OUT" | grep -q "is commit cccccccccccc, this haetty is commit bbbbbbbbbbbb" && [ -z "$(copied)" ] && ok "a release of another commit is refused" || bad "commit" "$OUT"
sed -i "s/\"version\":\"$VER\"/\"version\":\"0.90.2\"/" $W/srv/manifest.json; touch $W/srv/reload; sleep 0.8
OUT=$(printf '\n' | inst test-r)
[ -z "$(copied)" ] && ok "a release whose manifest changed after signing or another version is refused" || bad "version" "$OUT"

# 7. No remote daemon started or touched.
[ "$(rsock)" = 0 ] && ok "no remote daemon: no socket and no state folder content" || bad "daemon touched" "$(ls -A $W/rrt $W/rstate)"
[ "$(find $W/rhome/.local -mindepth 1 | wc -l)" = 2 ] && ok "nothing else appeared under the remote ~/.local (opt was removed by this test)" || bad "extra" "$(find $W/rhome/.local)"

kill $SRV $SP 2>/dev/null; haetty_reap 10 $SRV; haetty_reap 10 $SP
chmod -R u+w $W
echo "TOTAL remoteinstall: $P passed, $F failed"
exit $((F > 0))
