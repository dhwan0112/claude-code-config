# 2027-01-01: `webauthn.dll` is loaded at run time

Branch `windows/2027-01-01-webauthn-late-load`, on main `8d784873`.

## What was wrong

The password store (stage KC1, on main since `8d784873`) called eight functions of `webauthn.dll` through
`windows-sys`. Those calls are imports of `haetty.exe`: Windows resolves them before the program runs. A Windows whose
`webauthn.dll` is missing, or lacks one of the eight, does not start haetty at all, whether the password store is
used or not. The documents name Windows 10 1809 as the floor, and `webauthn.dll` of that version is reported to lack
`WebAuthNGetApiVersionNumber`.

It was found by the build shape check (`tools/check-build-shape.sh`) in the Linux gate of batch 16: `haetty.exe`
loaded a DLL outside the list. Reading the import table of the release program confirmed eight `WebAuthN*` imports and
no delay-load table. The check was right, so the list stays as it is.

## What changed

`keychain/webauthn.rs` loads the library itself: `LoadLibraryExW` with `LOAD_LIBRARY_SEARCH_SYSTEM32`, then the eight
entries by name, kept as typed function pointers for the life of the program. When the library or one entry is
missing, `available()` is false, so the settings panel shows the store as not available on this system, and a call
that still arrives ends with an error. The types and constants still come from `windows-sys`; no dependency is new.

The protected-area commit holds only `keychain/webauthn.rs`.

## What was checked, and what was not

- The unit tests of the keychain, with one new test: a library name that does not exist gives no WebAuthn, and this
  PC's `webauthn.dll` has all eight entries.
- `tools/check-build-shape.sh` on the program built from this branch (a debug build): no DLL outside the list.
- Not run: Windows 10 1809, or any Windows without `webauthn.dll`. A real security key was not touched; the person's
  check of the password store with a real key covers the loaded entries.
