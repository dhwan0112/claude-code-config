# 28. The desktops of the person's Linux machines in a tab (RD0: survey and measurements, design only)

**Status: proposal, 2026-12-26, branch `haetty/rd0` (stage RD0) from `haetty/rcproxy` `288b7ad` (which adds stage RD
to STAGES.md). On `main` with RD1, which builds the way (b) of §28.4 (view only), and RD2 ([design/29](29-remote-desktop-input.md), input).
RD0 itself is documents only: no code, protocol, setting, test or reference frame changed, and nothing
was installed, turned on or changed on kramers or pauli.** Record:
[history/2026-12-26-rd0.md](../history/2026-12-26-rd0.md). Stage text: [STAGES.md](../STAGES.md) "RD".

The person's text, 2026-12-26: from the Windows PC (KDH02) the remote desktops of the Linux laptops are too slow, each
machine needs a different program, and each opens a window of its own. The goal: a haetty tab or pane shows the
desktop of kramers or pauli and lets the person work on it, opened from the Hosts screen.

Numbering: written as 22; renumbered 28 on 2026-12-27 by the person's numbering table (relayed by the coordinating session: "설계 번호표: 22 키체인, 23 시스템 바, 24 탭 폭, 25·26 배치, 27 orch, 28·29 원격 데스크톱과 입력, 30 기기 목록, 31 agy."), because the keychain's approved CLAUDE.md line names design/22.

## 28.1 What the two machines run (read 2026-12-26, read only)

| | kramers | pauli |
|---|---|---|
| System | Ubuntu 26.04.1 LTS, kernel 7.0.0-43 | Ubuntu 24.04.4 LTS (Xubuntu), kernel 7.0.0-43 |
| Desktop session | GNOME Shell 50.1 on **Wayland** (`loginctl`: `Type=wayland`), XWayland for X clients | Xfce 4.18 (xfce4-session 4.18.3, xfwm4 4.18.0) on **X11** (`Type=x11`, `Display=:0`, LightDM, Xorg) |
| Screen | eDP-1 1920×1080 @ 60 Hz, **scale 1.25** (fractional, Mutter's `scale-monitor-framebuffer`) | eDP 1920×1200 (root window), 96 dpi in X, Xft DPI 108, window scaling 1; **lid closed, panel off** (`/proc/acpi/button/lid`: closed, eDP `dpms` Off) |
| Remote desktop server | **GNOME Remote Desktop 50.2** (`gnome-remote-desktop` package `50.2-0ubuntu0.1`), user service active, RDP on port 3389 on every address, screen-share mode `mirror-primary`, `view-only` false, authentication `credentials` (user name and password), FreeRDP 3.33.1 server library | **x11vnc** from `~/.local/opt/x11vnc` (not a package), user service `x11vnc-screen.service`, `-localhost -rfbport 5900 -rfbauth … -forever -shared -noxdamage`, listening on 127.0.0.1 and ::1 only (a VNC password file) |
| How KDH02 reaches it (as found) | an RDP connection to 3389 arrives from 127.0.0.1, so most likely through an SSH tunnel (two SSH connections from KDH02's tailnet address were open); the client's process is not visible without root | a VNC client on 127.0.0.1:5900; the server is localhost only, so through an SSH tunnel (two SSH connections from KDH02's tailnet address) |
| GPU and video encoder | Intel UHD Graphics 620 (Kaby Lake-R GT2); the hardware can encode H.264 and HEVC, but **no VA-API driver is installed** (no `iHD_drv_video.so` or `i965_drv_video.so`; GNOME Remote Desktop's log: "Did not initialize VAAPI: Failed to initialize VA display") | AMD Radeon (Barcelo, Ryzen 5 7530U); `mesa-va-drivers` 25.2.8, `intel-media-va-driver` and `i965-va-driver` installed; whether Ubuntu's Mesa build enables H.264 encoding was not read (`vainfo` is not installed) |
| CPU, memory | Core i5-8250U, 8 threads, 30 GiB | Ryzen 5 7530U, 12 threads, 38 GiB |

What GNOME Remote Desktop 50.x does with that (its source, `src/grd-rdp-render-context.c` and `grd-rdp-renderer.c` at
50.1, and its NEWS; §28.8): the hardware path (H.264 AVC420 or AVC444v2 through Vulkan and VA-API, zero-copy) needs
VA-API and a GPU that is not AMD; otherwise every frame is encoded in software as **RemoteFX Progressive** on the CPU.
On kramers the log shows the Vulkan part starting and VA-API failing, and the client (KDH02) offered AVC444 and AVC420,
so today's sessions are Progressive, encoded on the i5-8250U.

## 28.2 The path to KDH02

| Measured from kramers | Result |
|---|---|
| `tailscale status` | KDH02 `active; direct` (a LAN address); pauli `active; direct` (a LAN address): both **direct on the same LAN**, no DERP relay |
| `tailscale ping kdh02` | pong via the LAN address in 1 ms |
| `ping` KDH02 over the tailnet (10) | 0.85 / 1.24 / 2.14 ms (min / avg / max) |
| `ping` KDH02 on the LAN address (10) | 0.26 / 0.34 / 0.48 ms |
| `ping` pauli over the tailnet (10) | 0.63 / 0.96 / 1.31 ms |
| SSH throughput kramers → pauli (`dd` 512 MiB of zeros through `ssh pauli 'cat > /dev/null'`) | 20–28 MiB/s in two runs (18.3 s and 25.6 s), about 170–235 Mbit/s, with kramers at load 13–17 from other sessions' builds; close to x11vnc's own figure below |

x11vnc's own measurement of the client at connection (its log, 2026-12-26 21:30): "latency: 56.9 ms", "network rate
26167 KB/sec" (about 210 Mbit/s), Tight encoding with JPEG quality 92 (level 8), compression level 2, for a client at
127.0.0.1, that is through the SSH tunnel to the VNC viewer on KDH02. The network itself adds about 1 ms, so most of
those 57 ms are spent in the tunnel's ends, the encoder and the viewer.

## 28.3 Why it is slow, by candidate

| Candidate | kramers (RDP) | pauli (VNC) | Measured or estimated |
|---|---|---|---|
| Network path | direct LAN, 1 ms; not the cause | direct LAN, 1 ms; not the cause | measured |
| SSH tunnel | TCP in TCP, its own encryption on top of WireGuard; adds the ssh process's CPU and a second congestion window | the same | estimated: not measured separately |
| Encoding | software RemoteFX Progressive on a 4-core 2017 laptop CPU, because VA-API is missing; Progressive refines in passes, so motion looks soft then sharpens | Tight + JPEG Q92 on every changed rectangle, full 1920×1200 at 24 bits | estimated from the code paths and the logs; §28.5 measures the same kinds of work on kramers' CPU |
| Screen capture | Mutter's screen cast through PipeWire with damage; cheap | **`-noxdamage`**: x11vnc polls the whole frame by scanlines instead of using X DAMAGE hints (its man page: DAMAGE "greatly reduces the system load when not much is changing"), so a change is found only at the next poll and an idle desktop still costs CPU | x11vnc CPU 1.9 % averaged over 35 min with a client; the latency effect is estimated |
| The panel off | — | lid closed and eDP off: X keeps a 1920×1200 root, but whether Xfce's compositor or the driver throttles drawing with the panel off was not measured | unknown |
| Fractional scale | 1.25: the client gets a 1920×1080 frame that the Windows viewer scales again to its window, blurring text | — | estimated |
| The viewer | not identified (not visible from kramers); `mstsc` or another RDP client | not identified; a VNC viewer with Tight/JPEG | needs KDH02 (§28.7) |
| Two programs, two windows | yes, by design of the tools | | the person's report |

Ranking, as estimated: on kramers the software Progressive encoder is the first suspect (fix: a VA-API driver, see
§28.7's list), then the double scaling; on pauli the `-noxdamage` polling and the JPEG of large rectangles, then the
viewer. The network is not the cause on either.

## 28.4 The two ways

**(a) A Rust RDP or VNC client in haetty** that attaches to the server already on the machine: IronRDP for RDP
(GNOME Remote Desktop on kramers), a VNC client crate for x11vnc on pauli. haetty draws the decoded frames in a tab.

**(b) The haetty daemon on the machine captures the screen** (Wayland: the ScreenCast portal and PipeWire; X11:
MIT-SHM and DAMAGE through x11rb), encodes it and sends it over the existing link (the tailnet listener or the ssh
bridge, `Role::Control`), as a new kind of session; the window decodes and draws it.

| | (a) RDP/VNC client | (b) daemon capture |
|---|---|---|
| Latency | the server's encoder decides: kramers today Progressive in software; with VA-API, H.264. VNC: x11vnc's polling and Tight | haetty chooses: damage-driven capture, tiles of 64 px; estimated under 10 ms for a text change on a quiet machine (diff 1–1.5 ms, lz4 under 1.5 ms, the link 1 ms, decode and draw a few ms, §28.5); not measured end to end |
| Bandwidth (1920×1200, from §28.5) | the server's codec: RemoteFX Progressive or H.264 on kramers; on pauli Tight JPEG Q92, for which a full frame measured 354 KiB and 104 ms to encode on kramers' CPU | lossless tiles for text (typing under 1 KiB, a scroll 102 KiB, or almost nothing with a copy-rectangle message); JPEG tiles for a moving region (106 KiB a frame for 640×360), or H.264 (10–21 KiB a frame at 10 Mbit/s, at the CPU cost of §28.5) |
| CPU on the machine shown | the server's (today: software Progressive on kramers, polling x11vnc on pauli) | capture + diff + compress: §28.5 per frame on kramers' CPU |
| CPU on the viewer | RDP: RemoteFX/Progressive decode in Rust, H.264 decode (OpenH264 or Media Foundation); VNC: JPEG decode | lz4 or deflate decode, JPEG or H.264 decode: §28.5 |
| Executable size added | IronRDP with TLS (rustls) and EGFX, plus a VNC client: not published (§28.8); estimated a few MB | capture (x11rb, ashpd, pipewire), lz4, optionally OpenH264: +660 KiB for OpenH264's encoder and decoder (measured); the rest estimated under 1 MB |
| Dependencies | IronRDP (MIT/Apache, active), its TLS backend; VNC: `vnc-rs` ≤ 0.6.1 only (its `main` moved to a source-available licence, MITNC-1.1, §28.8), or an RFB client of our own (RFC 6143 is small) | x11rb (MIT/Apache), ashpd (MIT), pipewire-rs (MIT; links the system's libpipewire, MIT); OpenH264 (BSD-2) only if H.264 is used |
| RULES #5 (no webview, wgpu, UI framework) | met: decoded framebuffers drawn by softbuffer | met |
| RULES #3 (both platforms) | viewing from Linux and Windows alike: the client is in the window | viewing from both alike; capturing is Linux only, which is what the stage needs (the machines shown are Linux) |
| One executable | yes | yes, on both ends (the daemon is the same executable) |
| Credentials | **RDP needs the user name and password** (NLA/CredSSP); VNC needs its password: haetty would have to ask for, hold or pass them, which NORTH-STAR's "no credentials" condition forbids | **none**: the existing link's admission (same tailnet account, `tailnet-allow`, or the ssh bridge's own login) is the boundary |
| Wayland on kramers | through GNOME Remote Desktop's own consent and session | the ScreenCast portal asks the person once per grant, with `persist_mode = 2` and a restore token afterwards; from a daemon without a window the dialog's parent is empty, which the portal allows; whether it works from a daemon started over ssh is not documented and must be tried (RD1's first test) |
| Lid closed (pauli) | x11vnc keeps working on X | X capture keeps working on the root window |
| Different program per machine | one haetty, but two protocols inside it | one protocol |
| Input (RD2) | through the protocol, gated by the server | a new protected path (the RemoteDesktop portal or XTEST), designed in RD2 |

**Recommendation: (b), the daemon captures and sends over the existing link.** The deciding rows are the
credentials (RDP and VNC both need a password that haetty must not handle) and "one protocol for every machine"
(the person's second complaint). (b) also removes the SSH tunnel and lets haetty pick lossless tiles for text and a
video codec only where the screen moves. The cost is a protocol change, the Wayland portal's consent, and that the
machines shown need haetty's daemon running in the desktop session (both run one today; pauli's is 0.4.1 and needs the new version).

**Quick wins without haetty** (each needs the person's word, §28.7): a VA-API driver on kramers so GNOME Remote
Desktop encodes H.264 in hardware; x11vnc on pauli without `-noxdamage`; the Windows viewer at 100 % scale.

## 28.5 Measurements on kramers' CPU (a small program outside the repository)

The program (`rdbench`, in this session's scratch folder, not kept) composes a 1920×1200 desktop from haetty's own
reference-frame renders (text, the Git screen, the diff dock, two panes), then times, single-threaded, the median of
5–9 runs. kramers was at load 13–17 on 8 threads from other sessions' builds during the run (`tools/heavy.sh` slot
taken; no merge check was running), so the times are upper bounds; an idle machine is estimated 1.5–2× faster.
Frames: **typing** (10 characters change), **scroll** (the left half moves up one line), **video** (a 640×360
region of changing pixels; synthetic, so H.264 finds it easier than real video).

| Work | Time | Bytes |
|---|---|---|
| Raw frame | — | 6750 KiB |
| Whole frame, lz4 | 4.1 ms | 250 KiB |
| Whole frame, deflate level 1 | 14.5 ms | 242 KiB |
| Whole frame, JPEG q80 / q92 (Tight-like) | 54.6 / 104.0 ms | 227 / 354 KiB |
| JPEG q92 decode (zune-jpeg) | 13.3 ms | — |
| Find changed 64 px tiles (compare with the last frame) | 1.1–1.5 ms | typing 3, scroll 168, video 66 of 570 tiles |
| Typing: changed tiles lz4 / JPEG q92 | 0.01 / 0.5 ms | under 1 / 2 KiB |
| Scroll: changed tiles lz4 / deflate / JPEG q92 | 1.3 / 3.4 / 20.1 ms | 102 / 100 / 141 KiB |
| Video: changed tiles lz4 / deflate / JPEG q92 | 0.6 / 10.4 / 9.5 ms | 686 / 666 / 106 KiB |
| OpenH264, whole frame, screen-content mode, 4 Mbit/s: first (IDR) frame | encode 160 ms, decode 54 ms | 79 KiB |
| the same, later frames (typing, scroll, video) | encode 79–211 ms, decode 6–9 ms | 8–18 KiB |
| OpenH264 at 10 Mbit/s: IDR / later frames | encode 164 / 60–263 ms, decode 69 / 4–15 ms | 118 / 0–21 KiB |
| Executable: the program without / with OpenH264 (`opt-level = "s"`, thin LTO, stripped) | — | 869,792 / 1,545,512 bytes (+660 KiB) |

What follows:
- **Software H.264 of the whole screen is too slow on kramers' CPU**: 60–260 ms a frame is 4–15 frames a second at
  best. That is the same kind of work GNOME Remote Desktop's software path does today (RemoteFX Progressive rather
  than H.264), which supports §28.3's first suspect.
- **Changed tiles, compressed losslessly, are cheap and small for desktop work**: typing costs about 1.5 ms and under
  1 KiB; a scroll 2.5 ms and about 100 KiB (3 MB/s at 30 scrolls a second, well inside the 20–28 MiB/s link), and a
  copy-rectangle message would make it almost free.
- **Moving pictures need a lossy codec**: lossless tiles of the video region are 686 KiB a frame (20 MB/s at 30 fps);
  JPEG tiles 106 KiB in 9.5 ms; H.264 is far smaller but costs the CPU above unless a hardware encoder is used.
- Decoding on the viewer is cheap for lz4 and tiles, 13 ms for a full JPEG frame, 4–15 ms for an H.264 frame.

## 28.6 What RD1 (view only) would build, if (b) is approved

- A daemon-side capture source per desktop session: X11 through x11rb (SHM `GetImage` of damaged rectangles); Wayland
  through the ScreenCast portal (`persist_mode = 2`) and PipeWire, cursor as metadata.
- A new session kind on the existing link (`Role::Control` only; Observe gets nothing): tiles of 64 px, lz4 for
  changed tiles, a copy-rectangle message for scrolls and moved windows, JPEG for tiles that change in many frames in a
  row (moving pictures). No H.264 in RD1: in software it is too slow on kramers (§28.5); a hardware encoder
  (VA-API) or OpenH264 for a small moving region is a later choice, with OpenH264's patent question (§28.8) the
  person's.
- A tab or pane that draws the frames scaled to fit, opened from the Hosts screen (`Enter` on a machine with a
  `desktop` line); nothing opens on an event.
- No input of any kind in RD1.
- Tests: a fake X server or a recorded frame sequence through the daemon to a headless window; frame counts, sizes
  and a latency figure from a stamp in the frame.

## 28.7 What only the person can do or run

Changes on the machines (not done; each is the person's):
1. kramers: install `intel-media-va-driver-non-free` (or `intel-media-va-driver`) so GNOME Remote Desktop can use
   VA-API H.264; then reconnect and look for "VAAPI" in `journalctl --user -u gnome-remote-desktop`.
2. pauli: drop `-noxdamage` from `x11vnc-screen.service` (and consider `-ncache 0`, `-wait 10`), then restart it.
3. pauli: `sudo apt install vainfo` to read whether the AMD encoder offers H.264 (`vainfo --display drm`).
4. For (b)'s Wayland test in RD1: the person answers the ScreenCast portal's dialog on kramers once.

To run on KDH02 (PowerShell), to identify the viewers and measure the Windows side:

```powershell
Get-Process | Where-Object { $_.ProcessName -match 'mstsc|vnc|tight|ultra|real|remmina|rdp' } | Select-Object ProcessName, Id, CPU, WorkingSet64, Path
Get-NetTCPConnection -State Established | Where-Object { $_.RemotePort -in 22,3389,5900 -or $_.LocalPort -in 3389,5900 } | Select-Object LocalAddress, LocalPort, RemoteAddress, RemotePort, OwningProcess
tailscale ping -c 10 kramers
tailscale ping -c 10 pauli
Get-CimInstance Win32_VideoController | Select-Object Name, DriverVersion, CurrentHorizontalResolution, CurrentVerticalResolution
Get-ItemProperty 'HKCU:\Control Panel\Desktop\WindowMetrics' AppliedDPI
```

And, while a remote desktop is open and the person moves a window for 30 s: `Get-Counter '\Process(*)\% Processor
Time' -SampleInterval 1 -MaxSamples 30` for the viewer's CPU, and the viewer's own statistics if it shows them
(mstsc: the connection bar's signal icon).

## 28.8 Sources

- IronRDP: https://github.com/Devolutions/IronRDP (README: codecs, NLA via CredSSP, no I/O in the core),
  https://crates.io/crates/ironrdp (0.19.0, MIT OR Apache-2.0), https://docs.rs/ironrdp-egfx/latest/ironrdp_egfx/
  (MS-RDPEGFX, AVC420/AVC444, the application supplies the H.264 decoder; `openh264-bundled` builds lack Cisco's
  patent coverage), https://docs.rs/crate/ironrdp-tls/latest (one TLS backend to choose). Its binary size is not
  published and was not measured.
- VNC: https://crates.io/crates/vnc-rs (0.6.1 and earlier MIT OR Apache-2.0), https://github.com/HsuJv/vnc-rs (`main`
  relicensed to MITNC-1.1, source-available; Tight, ZRLE and Raw reported working; VNC password only),
  https://www.rfc-editor.org/rfc/rfc6143 (RFB 3.8), https://github.com/rfbproto/rfbproto/blob/master/rfbproto.rst
  (Tight, JPEG quality, VeNCrypt; community document).
- GNOME Remote Desktop: https://github.com/GNOME/gnome-remote-desktop/blob/50.1/README.md (modes, credentials through
  `grdctl`), https://github.com/GNOME/gnome-remote-desktop/blob/50.1/src/grd-rdp-render-context.c and
  `src/grd-rdp-renderer.c` (hardware AVC needs VA-API and a non-AMD GPU, else software RemoteFX Progressive),
  https://github.com/GNOME/gnome-remote-desktop/blob/51.1/NEWS (VA-API and Vulkan zero-copy on by default since 50.rc;
  AMD hardware encoding from 51.alpha). Read on GitHub's mirror at 50.1; kramers runs 50.2.
- x11vnc: https://github.com/LibVNC/x11vnc/blob/master/x11vnc.1 (`-noxdamage`, `-wait`, `-ncache`, `-threads`),
  https://github.com/LibVNC/x11vnc/blob/master/doc/FAQ.md; GPL-2.0, a server program only, unmaintained.
- Portals and PipeWire: https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html
  (`persist_mode`, single-use `restore_token`, `OpenPipeWireRemote`),
  https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html (input, for RD2),
  https://flatpak.github.io/xdg-desktop-portal/docs/window-identifiers.html (an empty parent window is allowed),
  https://crates.io/crates/ashpd (MIT), https://crates.io/crates/pipewire (MIT),
  https://github.com/PipeWire/pipewire/blob/master/LICENSE (the client library MIT). No official statement found on
  a portal screen cast started from a process without a window or over ssh.
- X11: https://crates.io/crates/x11rb (MIT OR Apache-2.0), https://docs.rs/x11rb/latest/x11rb/ (`shm`, `damage`
  features).
- Codecs: https://www.openh264.org/faq.html and https://www.openh264.org/BINARY_LICENSE.txt (source BSD-2; Cisco pays
  the patent royalties only for its own binary, downloaded separately at install; building from source leaves the fees
  to the builder), https://crates.io/crates/openh264 (0.9.10, BSD-2-Clause),
  https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-decoder (Media Foundation's H.264 decoder,
  4:2:0, up to 4096×2304), https://crates.io/crates/lz4_flex (MIT), https://crates.io/crates/zune-jpeg,
  https://crates.io/crates/jpeg-encoder ((MIT OR Apache-2.0) AND IJG), https://crates.io/crates/cros-libva (BSD-3,
  VA-API; last release 2024).
- Microsoft open specifications: MS-RDPBCGR
  https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-rdpbcgr/5073f4ed-1e93-45e1-b039-6e30c385867c,
  MS-RDPEGFX https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-rdpegfx/da5c75f9-cd99-450c-98c4-014a496942b0,
  MS-CSSP https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cssp/85f57821-40bb-46aa-bfcb-ba9590b8fc30
  ("securely delegate a user's credentials").

## 28.9 What the person decides before RD1

1. **The way (recommended: (b))**: the daemon captures the screen and sends it over the existing link, no RDP or
   VNC client and no password in haetty. Or (a), an RDP and a VNC client in haetty, which needs the servers'
   passwords and so a change of NORTH-STAR's "no credentials" condition.
2. **A protocol change** for (b) (a new session kind on the link): the next free protocol number when RD1 merges.
3. **The Wayland consent**: on kramers the ScreenCast portal shows its dialog once; haetty keeps the restore token
   in its state directory (recommended), or asks every time.
4. **Codecs in RD1** (recommended: lossless tiles, copy-rectangle and JPEG only, no H.264); H.264 later through a
   hardware encoder, or OpenH264 built from source with its patent fees the person's to judge.
5. **pauli's haetty**: its daemon is 0.4.1; RD1 needs the new version there (`haetty remote install` or the person's
   update).
6. **Quick wins now, without haetty** (§28.7): the VA-API driver on kramers and x11vnc without `-noxdamage` on
   pauli; each changes a machine and is the person's.
7. **Order**: RD stays after the PV stages, as written, or comes earlier.

RD1 starts only after the person answers 1–4 (waiting items 62–65 in
[waiting-for-person.md](../waiting-for-person.md)); 5–7 can be answered later.
