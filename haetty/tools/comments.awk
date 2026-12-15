function langof(f) {
  if (f ~ /\.rs$/) return "rs"
  if (f ~ /\.(sh|zsh)$/) return "sh"
  if (f ~ /\.(ps1|psm1)$/) return "ps"
  return ""
}

function isid(ch) {
  return ch != "" && (ch ~ /[A-Za-z0-9_]/ || ch > "\177")
}

function hashes(k,   s) {
  s = ""
  while (k-- > 0) s = s "#"
  return s
}

function found(s, e, allowed,   text) {
  if (allowed) return
  if (mode == "spans") { printf "%s\t%d\t%d\t%d\n", FILENAME, FNR, s, e; return }
  text = e ? substr($0, s, e - s + 1) : substr($0, s)
  if (lastreport != FILENAME ":" FNR) printf "%s:%d: %s\n", FILENAME, FNR, text
  lastreport = FILENAME ":" FNR
  count++
}

function onlyspace(s) {
  return s ~ /^[ \t]*$/
}

function rsline(line,   n, i, c, d, p, j, h, k, ok, alone, txt) {
  n = length(line); i = 1; bs = 1
  while (i <= n) {
    c = substr(line, i, 1)
    if (st == "b") {
      d = substr(line, i, 2)
      if (d == "/*") { depth++; i += 2; continue }
      if (d == "*/") {
        depth--; i += 2
        if (depth == 0) { found(bs, i - 1, 0); st = "n" }
        continue
      }
      i++; continue
    }
    if (st == "s") {
      if (c == "\\") { i += 2; continue }
      if (c == "\"") st = "n"
      i++; continue
    }
    if (st == "r") {
      if (c == "\"" && substr(line, i + 1, rawh) == hashes(rawh)) { i += 1 + rawh; st = "n"; continue }
      i++; continue
    }
    d = substr(line, i, 2)
    if (d == "//") {
      alone = onlyspace(substr(line, 1, i - 1))
      txt = substr(line, i)
      ok = 0
      if (alone && txt ~ /^\/\/ SAFETY/) ok = 1
      else if (alone && safeline == FNR - 1 && txt ~ /^\/\/([ \t]|$)/) ok = 1
      if (ok) safeline = FNR
      found(i, 0, ok)
      return
    }
    if (d == "/*") { st = "b"; depth = 1; bs = i; i += 2; continue }
    if (c == "#" && substr(line, i) ~ /^#!?\[[ \t]*doc[ \t]*=/) { found(i, 0, 0); return }
    if (c == "\"") { st = "s"; i++; continue }
    if (c == "r") {
      p = substr(line, i - 1, 1)
      if (!isid(p) || ((p == "b" || p == "c") && !isid(substr(line, i - 2, 1)))) {
        j = i + 1; h = 0
        while (substr(line, j, 1) == "#") { h++; j++ }
        if (substr(line, j, 1) == "\"") { st = "r"; rawh = h; i = j + 1; continue }
      }
      i++; continue
    }
    if (c == "'") {
      p = substr(line, i + 1, 1)
      if (p == "\\") {
        j = index(substr(line, i + 3), "'")
        i = j ? i + 3 + j : n + 1
        continue
      }
      if (p != "" && substr(line, i + 2, 1) == "'") { i += 3; continue }
      if (p > "\177") {
        k = i + 2
        while (k <= i + 4 && substr(line, k, 1) > "\177") k++
        if (substr(line, k, 1) == "'") { i = k + 1; continue }
      }
      i++; continue
    }
    i++
  }
  if (st == "b") found(bs, 0, 0)
}

function shline(line,   n, i, c, p, j, w, q, strip, t) {
  if (st == "hd") {
    t = line
    if (hdstrip[hdi]) sub(/^\t+/, "", t)
    if (t == hdw[hdi]) { hdi++; if (hdi > nhd) { st = "n"; nhd = 0 } }
    return
  }
  if (FNR == 1 && substr(line, 1, 2) == "#!") return
  n = length(line); i = 1
  while (i <= n) {
    c = substr(line, i, 1)
    if (st == "sq") { if (c == "'") st = "n"; i++; continue }
    if (st == "ansi") { if (c == "\\") { i += 2; continue }; if (c == "'") st = "n"; i++; continue }
    if (st == "dq") {
      if (c == "\\") { i += 2; continue }
      if (c == "\"") st = "n"
      else if (substr(line, i, 2) == "$(") { sp++; stk[sp] = "dq"; pd[sp] = 0; bq[sp] = 0; st = "n"; i++ }
      else if (c == "`") { sp++; stk[sp] = "dq"; pd[sp] = 0; bq[sp] = 1; st = "n" }
      i++; continue
    }
    if (c == "\\") { i += 2; continue }
    if (c == "`") {
      if (sp > 0 && bq[sp]) { st = stk[sp]; sp-- } else { sp++; stk[sp] = "n"; pd[sp] = 0; bq[sp] = 1 }
      i++; continue
    }
    if (c == "(" && sp > 0) { pd[sp]++; i++; continue }
    if (c == ")" && sp > 0 && !bq[sp]) {
      if (pd[sp] == 0) { st = stk[sp]; sp-- } else pd[sp]--
      i++; continue
    }
    if (c == "'") { st = substr(line, i - 1, 1) == "$" ? "ansi" : "sq"; i++; continue }
    if (c == "\"") { st = "dq"; i++; continue }
    if (c == "#") {
      p = i == 1 ? " " : substr(line, i - 1, 1)
      if (p ~ /[ \t;&|()<>]/) { found(i, 0, 0); break }
      i++; continue
    }
    if (substr(line, i, 2) == "<<" && substr(line, i, 3) != "<<<") {
      j = i + 2; strip = 0
      if (substr(line, j, 1) == "-") { strip = 1; j++ }
      while (substr(line, j, 1) ~ /[ \t]/) j++
      q = substr(line, j, 1)
      if (q == "'" || q == "\"" || q == "\\") j++; else q = ""
      w = ""
      while (substr(line, j, 1) ~ /[A-Za-z0-9_]/) { w = w substr(line, j, 1); j++ }
      if (w ~ /^[A-Za-z_]/) {
        if ((q == "'" || q == "\"") && substr(line, j, 1) == q) j++
        nhd++; hdw[nhd] = w; hdstrip[nhd] = strip
        i = j; continue
      }
      i += 2; continue
    }
    i++
  }
  if (st == "n" && nhd > 0) { st = "hd"; hdi = 1 }
}

function psline(line,   n, i, c, p, txt) {
  n = length(line); i = 1; bs = 1
  if (st == "hsq" || st == "hdq") {
    if (substr(line, 1, 2) == (st == "hsq" ? "'@" : "\"@")) { st = "n"; i = 3 } else return
  }
  while (i <= n) {
    c = substr(line, i, 1)
    if (st == "blk") {
      if (substr(line, i, 2) == "#>") { i += 2; found(bs, i - 1, 0); st = "n"; continue }
      i++; continue
    }
    if (st == "sq") {
      if (c == "'") { if (substr(line, i + 1, 1) == "'") { i += 2; continue }; st = "n" }
      i++; continue
    }
    if (st == "dq") {
      if (c == "`") { i += 2; continue }
      if (c == "\"") { if (substr(line, i + 1, 1) == "\"") { i += 2; continue }; st = "n" }
      i++; continue
    }
    if (c == "`") { i += 2; continue }
    if (substr(line, i, 2) == "<#") { st = "blk"; bs = i; i += 2; continue }
    if (substr(line, i, 2) == "@'" && onlyspace(substr(line, i + 2))) { st = "hsq"; return }
    if (substr(line, i, 2) == "@\"" && onlyspace(substr(line, i + 2))) { st = "hdq"; return }
    if (c == "'") { st = "sq"; i++; continue }
    if (c == "\"") { st = "dq"; i++; continue }
    if (c == "#") {
      p = i == 1 ? " " : substr(line, i - 1, 1)
      if (p ~ /[ \t;(){}|,=]/) {
        txt = substr(line, i)
        found(i, 0, onlyspace(substr(line, 1, i - 1)) && tolower(txt) ~ /^#requires[ \t]/)
        break
      }
      i++; continue
    }
    i++
  }
  if (st == "blk") found(bs, 0, 0)
}

FNR == 1 { lang = langof(FILENAME); st = "n"; depth = 0; nhd = 0; sp = 0; safeline = -1 }
{
  sub(/\r$/, "")
  if (lang == "rs") rsline($0)
  else if (lang == "sh") shline($0)
  else if (lang == "ps") psline($0)
}
END { if (mode != "spans") exit count > 0 }
