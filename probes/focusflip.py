"""Takes the front from the game's window and gives it back, and covers it without taking the front, while
sampling who is in front and where the mouse is held: the two ways a present or the mouse can be caught by a
change of focus (docs/topics/workflow.md "The window watch"). Started beside a run (Run.ps1), ends by itself.

    python probes/focusflip.py <tag> --exe <larp.exe> [--start 80] [--rounds 9] [--every 10] [--hold 4]

Rounds by turns: `console` (larp's own console window to the front, if it is a classic one), `away` (a window of
this script's, off the picture, takes the front: focus without cover), `cover` (a top-most window over a part of the
picture that never takes the front: cover without focus), `both` (one over the whole picture that takes the front, as
Alt+Tab to a maximized program). It acts only while the game's window is in front, and
touches no window but the game's, larp's console and its own. Writes Logs/focusflip-<tag>.csv (a sample each 50 ms)
and prints the shares; changes are said in UTC, as the run's log.
"""
import argparse, csv, ctypes as C, datetime as D, os, sys, time
from ctypes import wintypes as W

from roots import ROOT

u, k = C.WinDLL("user32", use_last_error=True), C.WinDLL("kernel32", use_last_error=True)
LRESULT = C.c_ssize_t
WNDPROC = C.WINFUNCTYPE(LRESULT, W.HWND, W.UINT, W.WPARAM, W.LPARAM)
ENUM = C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
u.DefWindowProcW.argtypes, u.DefWindowProcW.restype = [W.HWND, W.UINT, W.WPARAM, W.LPARAM], LRESULT
u.CreateWindowExW.argtypes = [W.DWORD, W.LPCWSTR, W.LPCWSTR, W.DWORD, C.c_int, C.c_int, C.c_int, C.c_int, W.HWND, W.HMENU, W.HINSTANCE, W.LPVOID]
u.CreateWindowExW.restype = W.HWND
u.GetForegroundWindow.restype = W.HWND
for f in ("GetClassNameW", "GetWindowThreadProcessId", "ShowWindow", "SetForegroundWindow", "BringWindowToTop", "SetWindowPos",
          "GetClientRect", "ClientToScreen", "IsWindowVisible"):
    getattr(u, f).argtypes = {"GetClassNameW": [W.HWND, W.LPWSTR, C.c_int], "GetWindowThreadProcessId": [W.HWND, C.POINTER(W.DWORD)],
        "ShowWindow": [W.HWND, C.c_int], "SetWindowPos": [W.HWND, W.HWND, C.c_int, C.c_int, C.c_int, C.c_int, W.UINT],
        "GetClientRect": [W.HWND, C.POINTER(W.RECT)], "ClientToScreen": [W.HWND, C.POINTER(W.POINT)]}.get(f, [W.HWND])
k.GetModuleHandleW.argtypes, k.GetModuleHandleW.restype = [W.LPCWSTR], W.HMODULE
k.OpenProcess.restype, k.OpenProcess.argtypes = W.HANDLE, [W.DWORD, W.BOOL, W.DWORD]
k.QueryFullProcessImageNameW.argtypes = [W.HANDLE, W.DWORD, W.LPWSTR, C.POINTER(W.DWORD)]
k.CloseHandle.argtypes = [W.HANDLE]


class WNDCLASS(C.Structure):
    _fields_ = [("style", W.UINT), ("proc", WNDPROC), ("a", C.c_int), ("b", C.c_int), ("inst", W.HINSTANCE), ("icon", W.HICON),
                ("cursor", W.HANDLE), ("brush", W.HBRUSH), ("menu", W.LPCWSTR), ("name", W.LPCWSTR)]


def cls(h):
    b = C.create_unicode_buffer(128)
    u.GetClassNameW(h, b, 128)
    return b.value


def pid(h):
    p = W.DWORD()
    u.GetWindowThreadProcessId(h, C.byref(p))
    return p.value


def path(p):
    h = k.OpenProcess(0x1000, False, p)
    if not h:
        return ""
    b, n = C.create_unicode_buffer(600), W.DWORD(600)
    ok = k.QueryFullProcessImageNameW(h, 0, b, C.byref(n))
    k.CloseHandle(h)
    return b.value if ok else ""


def windows(exe):
    """The game's window and larp's classic console window, by class, of the process with this path."""
    got = {}

    def one(h, _):
        c = cls(h)
        if c in ("sgaWindowClass", "ConsoleWindowClass") and u.IsWindowVisible(h) and path(pid(h)).lower() == exe.lower():
            got.setdefault(c, h)
        return True
    u.EnumWindows(ENUM(one), 0)
    return got.get("sgaWindowClass"), got.get("ConsoleWindowClass")


def rect(h):
    r, p = W.RECT(), W.POINT(0, 0)
    if not h or not u.GetClientRect(h, C.byref(r)):
        return None
    u.ClientToScreen(h, C.byref(p))
    return p.x, p.y, p.x + r.right, p.y + r.bottom


def clip():
    r = W.RECT()
    u.GetClipCursor(C.byref(r))
    return r.left, r.top, r.right, r.bottom


def near(a, b):
    return a and b and all(abs(x - y) <= 2 for x, y in zip(a, b))


def front(h):
    """`h` to the front, this thread's input joined to the front thread's for the call (as larp's front_try)."""
    fg = u.GetForegroundWindow()
    other, me = (u.GetWindowThreadProcessId(fg, None) if fg else 0), k.GetCurrentThreadId()
    joined = other and other != me and u.AttachThreadInput(me, other, 1)
    u.BringWindowToTop(h)
    u.SetForegroundWindow(h)
    if joined:
        u.AttachThreadInput(me, other, 0)
    return u.GetForegroundWindow() == h


def utc():
    return D.datetime.now(D.timezone.utc).strftime("%H:%M:%S.%f")[:-3]


def main():
    a = argparse.ArgumentParser()
    a.add_argument("tag"); a.add_argument("--exe", required=True)
    a.add_argument("--start", type=float, default=80); a.add_argument("--rounds", type=int, default=9)
    a.add_argument("--every", type=float, default=10); a.add_argument("--hold", type=float, default=4)
    a.add_argument("--wait", type=float, default=300)
    a = a.parse_args()
    u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
    end = time.time() + a.wait
    game = None
    while not game and time.time() < end:
        game, console = windows(a.exe)
        time.sleep(0.5)
    if not game:
        sys.exit("no window of the game's: nothing done")
    t0 = time.time()
    print(utc(), "the game's window is there", rect(game), "console", bool(console), flush=True)
    proc = WNDPROC(lambda h, m, w, l: u.DefWindowProcW(h, m, w, l))
    inst = k.GetModuleHandleW(None)
    wc = WNDCLASS(proc=proc, inst=inst, brush=6, name="larp_focusflip")
    u.RegisterClassW(C.byref(wc))
    TOOL, TOPMOST, NOACT, POPUP = 0x80, 0x8, 0x08000000, 0x80000000
    away = u.CreateWindowExW(TOOL, "larp_focusflip", "away", POPUP, -31000, -31000, 200, 120, None, None, inst, None)
    g = rect(game)
    cover = u.CreateWindowExW(TOOL | TOPMOST | NOACT, "larp_focusflip", "cover", POPUP, g[0] + 60, g[1] + 60, 420, 260, None, None, inst, None)
    both = u.CreateWindowExW(TOOL, "larp_focusflip", "both", POPUP, g[0], g[1], g[2] - g[0], g[3] - g[1], None, None, inst, None)
    names = {game: "game", away: "away", cover: "cover", both: "both"}
    rows, state, done, next_at, back_at = [], "", 0, t0 + a.start, None
    msg = W.MSG()
    while path(pid(game)) and time.time() < end + 600:
        now = time.time()
        while u.PeekMessageW(C.byref(msg), None, 0, 0, 1):
            u.TranslateMessage(C.byref(msg)); u.DispatchMessageW(C.byref(msg))
        if not console:
            console = windows(a.exe)[1]
        if console:
            names[console] = "console"
        fg = u.GetForegroundWindow()
        who = names.get(fg, "other:" + cls(fg)) if fg else "none"
        c = clip()
        held = "game" if near(c, rect(game)) else "console" if near(c, rect(console)) else "free"
        rows.append((utc(), round(now - t0, 2), who, state, held, *c))
        if back_at and now >= back_at:
            if state == "cover":
                u.ShowWindow(cover, 0)
            else:
                ok = front(game) if u.GetForegroundWindow() in (console, away, both) else None
                u.ShowWindow(away, 0); u.ShowWindow(both, 0)
                print(utc(), "back to the game:", ok, flush=True)
            print(utc(), "end", state, flush=True)
            state, back_at, next_at = "", None, now + a.every - a.hold
        elif not back_at and done < a.rounds and now >= next_at:
            if fg != game:
                next_at = now + 2
                print(utc(), "not the game in front:", who, flush=True)
            else:
                kinds = (["console"] if console else []) + ["both", "away", "cover"]
                state = kinds[done % len(kinds)]
                done += 1
                if state == "cover":
                    u.ShowWindow(cover, 4); u.SetWindowPos(cover, W.HWND(-1), 0, 0, 0, 0, 0x13)
                    ok = True
                else:
                    to = {"console": console, "away": away, "both": both}[state]
                    if state != "console":
                        u.ShowWindow(to, 4)
                    ok = front(to)
                print(utc(), "begin", state, ok, flush=True)
                back_at = now + a.hold
        elif not back_at and done >= a.rounds:
            break
        time.sleep(0.05)
    out = os.path.join(ROOT, "Logs", f"focusflip-{a.tag}.csv")
    with open(out, "w", newline="") as f:
        w = csv.writer(f)
        w.writerow("utc,s,front,round,held,left,top,right,bottom".split(","))
        w.writerows(rows)
    print("samples", len(rows), "->", out)
    for who in sorted({r[2] for r in rows}):
        of = [r for r in rows if r[2] == who]
        print(f"  in front {who}: {len(of)}; mouse held in the game {sum(r[4] == 'game' for r in of)}, "
              f"in the console {sum(r[4] == 'console' for r in of)}, free {sum(r[4] == 'free' for r in of)}")


main()
