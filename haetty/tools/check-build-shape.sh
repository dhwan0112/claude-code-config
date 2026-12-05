#!/usr/bin/env bash
# The shape of the build (CLAUDE.md "Hard requirements"; RULES #5, #7): no web view, wgpu or general UI framework in the
# dependency graph, and the release binaries load nothing beyond the system's own libraries.
#   tools/check-build-shape.sh [TARGET_DIR]       (the gate runs it after its builds; TARGET_DIR defaults to ./target)
#   HAETTY_SHAPE_LOCK, HAETTY_SHAPE_ELF, HAETTY_SHAPE_EXE override the files read (the self-test's fixtures)
cd "$(dirname "$0")/.." || exit 2
T=${1:-${CARGO_TARGET_DIR:-$PWD/target}}
lock=${HAETTY_SHAPE_LOCK:-Cargo.lock}
fail=0
denied='^(wgpu|wgpu-core|egui|eframe|iced|iced_winit|gpui|wry|tao|tauri|webkit2gtk|webview2-com|slint|druid|xilem|gtk|gtk4|qt_core|cxx-qt|fltk|electron.*)$'
found=$(awk -F'"' '/^name = /{print $2}' "$lock" | grep -E "$denied" | sort -u | paste -sd' ')
[ -z "$found" ] || { echo "a web view, GPU renderer or UI framework is in $lock: $found (the terminal stays light: CLAUDE.md)"; fail=1; }
elf_ok='^(libc\.so\.6|libm\.so\.6|libgcc_s\.so\.1|ld-linux-x86-64\.so\.2|libdl\.so\.2|libpthread\.so\.0|librt\.so\.1)$'
dll_ok='^(advapi32|api-ms-win-[a-z0-9-]+|bcrypt|bcryptprimitives|comctl32|comdlg32|crypt32|dwmapi|gdi32|imm32|kernel32|msvcrt|ncrypt|ntdll|ole32|oleaut32|secur32|shell32|shlwapi|user32|userenv|uxtheme|version|winmm|ws2_32|dbghelp|propsys|wtsapi32|setupapi|powrprof|iphlpapi|winhttp)\.dll$'
elfs=${HAETTY_SHAPE_ELF:-$T/release/haetty $T/release/haetty-headless}
exes=${HAETTY_SHAPE_EXE:-$T/x86_64-pc-windows-gnu/release/haetty.exe $T/x86_64-pc-windows-gnu/release/haetty-headless.exe}
for b in $elfs; do
  [ -f "$b" ] || { echo "missing: $b"; fail=1; continue; }
  bad=$(readelf -d "$b" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | grep -vE "$elf_ok" | paste -sd' ')
  [ -z "$bad" ] || { echo "$b needs libraries beyond the system's own: $bad (X11 and Wayland are loaded at run time)"; fail=1; }
done
for b in $exes; do
  [ -f "$b" ] || { echo "missing: $b"; fail=1; continue; }
  bad=$(x86_64-w64-mingw32-objdump -p "$b" | sed -n 's/.*DLL Name: //p' | tr 'A-Z' 'a-z' | grep -vE "$dll_ok" | sort -u | paste -sd' ')
  [ -z "$bad" ] || { echo "$b loads DLLs that are not Windows' own: $bad (one executable, system DLLs only)"; fail=1; }
done
[ $fail = 0 ] && echo "build shape: no UI framework in $lock, system libraries only"
exit $fail
