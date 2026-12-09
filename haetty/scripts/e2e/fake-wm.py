#!/usr/bin/env python3
# The two window-manager answers titlebar.sh checks, under Xvfb without a window manager (libX11 through ctypes,
# nothing to install): a _NET_WM_STATE client message to the root window sets the window's _NET_WM_STATE property
# (add, remove, toggle; what `xprop` then reads), and WM_CHANGE_STATE IconicState unmaps the window and sets WM_STATE
# Iconic (minimized). It only listens (SubstructureNotify on the root): windows map as without it.
# usage: fake-wm.py (runs until killed by its PID)
import ctypes
import ctypes.util
import sys

x = ctypes.cdll.LoadLibrary(ctypes.util.find_library("X11") or "libX11.so.6")
x.XOpenDisplay.restype = ctypes.c_void_p
x.XOpenDisplay.argtypes = [ctypes.c_char_p]
x.XDefaultRootWindow.restype = ctypes.c_ulong
x.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
x.XInternAtom.restype = ctypes.c_ulong
x.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
x.XSelectInput.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_long]
x.XNextEvent.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
x.XChangeProperty.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_int,
                              ctypes.c_int, ctypes.c_void_p, ctypes.c_int]
x.XUnmapWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
x.XFlush.argtypes = [ctypes.c_void_p]


class ClientMessage(ctypes.Structure):
    _fields_ = [("type", ctypes.c_int), ("serial", ctypes.c_ulong), ("send_event", ctypes.c_int),
                ("display", ctypes.c_void_p), ("window", ctypes.c_ulong), ("message_type", ctypes.c_ulong),
                ("format", ctypes.c_int), ("l", ctypes.c_long * 5)]


class Event(ctypes.Union):
    _fields_ = [("type", ctypes.c_int), ("client", ClientMessage), ("pad", ctypes.c_long * 24)]


d = x.XOpenDisplay(None)
if not d:
    sys.exit("fake-wm: no display")
root = x.XDefaultRootWindow(d)
atom = lambda n: x.XInternAtom(d, n.encode(), 0)
NET_WM_STATE, WM_CHANGE_STATE, WM_STATE, ATOM = atom("_NET_WM_STATE"), atom("WM_CHANGE_STATE"), atom("WM_STATE"), 4
CLIENT_MESSAGE, SUBSTRUCTURE_NOTIFY, ICONIC = 33, 1 << 19, 3
x.XSelectInput(d, root, SUBSTRUCTURE_NOTIFY)
x.XFlush(d)
states = {}
print("fake-wm: listening", flush=True)
ev = Event()
while True:
    x.XNextEvent(d, ctypes.byref(ev))
    if ev.type != CLIENT_MESSAGE:
        continue
    m = ev.client
    if m.message_type == NET_WM_STATE:
        have = states.setdefault(m.window, [])
        for a in (m.l[1], m.l[2]):
            if not a:
                continue
            on = {0: False, 1: True}.get(m.l[0], a not in have)
            if on and a not in have:
                have.append(a)
            if not on and a in have:
                have.remove(a)
        arr = (ctypes.c_ulong * max(len(have), 1))(*have)
        x.XChangeProperty(d, m.window, NET_WM_STATE, ATOM, 32, 0, arr, len(have))
        print(f"fake-wm: _NET_WM_STATE of {m.window:#x}: {len(have)} state(s)", flush=True)
    elif m.message_type == WM_CHANGE_STATE and m.l[0] == ICONIC:
        arr = (ctypes.c_ulong * 2)(ICONIC, 0)
        x.XChangeProperty(d, m.window, WM_STATE, WM_STATE, 32, 0, arr, 2)
        x.XUnmapWindow(d, m.window)
        print(f"fake-wm: {m.window:#x} iconified", flush=True)
    x.XFlush(d)
