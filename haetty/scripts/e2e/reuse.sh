#!/usr/bin/env bash
_re_here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
_re_proj=$(cd "$_re_here/../.." && pwd)
. "$_re_proj/tools/machine.sh"
reuse_dir() { echo "${HAETTY_E2E_PASSES:-$HAETTY_WORK/e2e-pass}"; }
reuse_wanted() { [ "${E2E_REUSE_PASS:-}" = same-day ]; }
reuse_clean() { [ -z "$(git -C "$_re_proj" status --porcelain -- .)" ]; }
reuse_code() {
  { git -C "$_re_proj" ls-tree -r HEAD -- . | grep -vE $'\t''(docs/|.*\.md$)'; git -C "$_re_proj" rev-parse -q --verify "HEAD:./docs/RULES.md"; } | sha1sum | cut -c1-12
}
reuse_key() {
  local rv zv
  rv=$(rustc -V 2> /dev/null) && zv=$(zig version 2> /dev/null) || return 1
  printf '%s\n' haetty-e2e-pass-key "what=$1" "code=$(reuse_code)" "$rv" "$zv" "host=$(hostname)" | sha256sum | cut -d' ' -f1
}
reuse_binary_current() {
  local bin=${CARGO_TARGET_DIR:-$_re_proj/target}/release/haetty v
  [ -x "$bin" ] || return 1
  v=$(env -u DISPLAY -u WAYLAND_DISPLAY HAETTY_INSTANCE=probe "$bin" --version 2> /dev/null) || return 1
  case "$v" in *"commit $(git -C "$_re_proj" rev-parse --short=12 HEAD),"*) return 0 ;; *) return 1 ;; esac
}
reuse_hit() {
  local key f line n=0 hdr=0 fk='' fw='' fc='' fcode='' fd=''
  reuse_clean && key=$(reuse_key "$1") || return 1
  f=$(reuse_dir)/$key
  [ -f "$f" ] && [ ! -L "$f" ] || return 1
  while IFS= read -r line; do
    n=$((n + 1))
    case "$n:$line" in
      1:"haetty-e2e-pass 1") hdr=1 ;;
      2:key=*) fk=${line#key=} ;;
      3:what=*) fw=${line#what=} ;;
      4:commit=*) fc=${line#commit=} ;;
      5:code=*) fcode=${line#code=} ;;
      6:date=*) fd=${line#date=} ;;
      *) return 1 ;;
    esac
  done < "$f"
  [ "$n" = 6 ] && [ $hdr = 1 ] && [ "$fk" = "$key" ] && [ "$fw" = "$1" ] || return 1
  [[ "$fc" =~ ^[0-9a-f]{7,40}$ ]] && [[ "$fcode" =~ ^[0-9a-f]{12}$ ]] && [ "$fcode" = "$(reuse_code)" ] && [ "$fd" = "$(date +%F)" ] || return 1
  reuse_commit=$fc reuse_date=$fd reuse_state=$fcode
}
reuse_say() { echo "$1: reused the pass of $reuse_date at $reuse_commit (same code state $reuse_state, same machine and toolchain, $2); nothing ran"; }
reuse_record() {
  local key d tmp
  reuse_clean && key=$(reuse_key "$1") || return 1
  d=$(reuse_dir)
  mkdir -p "$d" 2> /dev/null && tmp=$(mktemp "$d/.tmp.XXXXXX" 2> /dev/null) || return 1
  printf 'haetty-e2e-pass 1\nkey=%s\nwhat=%s\ncommit=%s\ncode=%s\ndate=%s\n' "$key" "$1" "$(git -C "$_re_proj" rev-parse --short=12 HEAD)" "$(reuse_code)" "$(date +%F)" > "$tmp" \
    && mv -f "$tmp" "$d/$key" || { rm -f "$tmp"; return 1; }
}
