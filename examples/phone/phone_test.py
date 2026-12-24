#!/usr/bin/env python3
"""Tests an Android app on a real phone or an emulator, with adb only. The steps are in steps.json.

  python3 phone_test.py               all parts
  python3 phone_test.py --only NAME   one part
"""
import json, os, re, shlex, shutil, subprocess, sys, time
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "report")
WAIT = float(os.environ.get("PHONE_TEST_WAIT", "15"))
ADB = shutil.which("adb") or os.path.expanduser("~/Library/Android/sdk/platform-tools/adb")


class Wrong(Exception):
    pass


def adb(*args, binary=False):
    try:
        r = subprocess.run([ADB, *args], capture_output=True, timeout=40)
    except (OSError, subprocess.TimeoutExpired) as e:
        raise Wrong(f"adb does not answer ({type(e).__name__})")
    if r.returncode:
        raise Wrong("adb: " + r.stderr.decode(errors="replace").strip()[:200])
    return r.stdout if binary else r.stdout.decode(errors="replace")


def shell(*args):
    return adb("shell", " ".join(shlex.quote(a) for a in args))


def screen():
    """All elements that the phone shows now: (text, centre x, centre y)."""
    raw = adb("exec-out", "uiautomator", "dump", "/dev/tty")
    end = raw.find("</hierarchy>")
    if end < 0:
        return []
    found = []
    for n in ET.fromstring(raw[raw.index("<hierarchy"):end + 12]).iter("node"):
        box = [int(v) for v in re.findall(r"-?\d+", n.get("bounds", ""))]
        if len(box) == 4:
            for key in ("text", "content-desc", "hint", "resource-id"):
                if n.get(key):
                    found.append((n.get(key), (box[0] + box[2]) // 2, (box[1] + box[3]) // 2))
    return found


def find(text, wait=WAIT):
    """The whole text first, then a part of it. Waits until it is there."""
    low, end = text.lower(), time.time() + wait
    while True:
        all_ = screen()
        for hit in ([e for e in all_ if e[0].lower() == low], [e for e in all_ if low in e[0].lower()]):
            if hit:
                return hit[0]
        if time.time() > end:
            raise Wrong(f'"{text}" is not on the screen')
        time.sleep(0.5)


def secret(value):
    """$NAME comes from the environment, so no password is in the file or in the report."""
    if not value.startswith("$"):
        return value
    if value[1:] not in os.environ:
        raise Wrong(f"{value[1:]} is not set in the environment")
    return os.environ[value[1:]]


def picture(name):
    try:
        data = adb("exec-out", "screencap", "-p", binary=True)
    except Wrong:
        return
    with open(os.path.join(OUT, re.sub(r"[^\w-]+", "-", name.lower()) + ".png"), "wb") as f:
        f.write(data)


def do(step, app):
    (what, value), = [(k, v) for k, v in step.items() if k != "app"]
    if what == "open":
        package = value or app
        shell("am", "force-stop", package)
        shell("monkey", "-p", package, "-c", "android.intent.category.LAUNCHER", "1")
    elif what == "tap":
        _, x, y = find(value)
        shell("input", "tap", str(x), str(y))
    elif what == "type":
        shell("input", "text", secret(value).replace(" ", "%s"))
    elif what == "see":
        find(value)
    elif what == "gone":
        end = time.time() + WAIT
        while any(value.lower() in e[0].lower() for e in screen()):
            if time.time() > end:
                raise Wrong(f'"{value}" is still on the screen')
            time.sleep(0.5)
    elif what == "back":
        shell("input", "keyevent", "BACK")
    elif what == "down":
        size = re.findall(r"(\d+)x(\d+)", shell("wm", "size"))[-1]
        w, h = int(size[0]), int(size[1])
        shell("input", "swipe", str(w // 2), str(h * 7 // 10), str(w // 2), str(h * 3 // 10), "300")
    elif what == "wait":
        time.sleep(float(value))
    else:
        raise Wrong(f"unknown step: {what}")


def main():
    with open(os.path.join(HERE, "steps.json")) as f:
        plan = json.load(f)
    parts = plan["parts"]
    if "--only" in sys.argv:
        name = sys.argv[sys.argv.index("--only") + 1]
        if name not in parts:
            sys.exit(f"no part {name}; parts: {', '.join(parts)}")
        parts = {name: parts[name]}
    if not any(l.endswith("\tdevice") for l in adb("devices").splitlines()):
        sys.exit("FAIL no phone: connect one and allow USB debugging")
    os.makedirs(OUT, exist_ok=True)
    with open(os.path.join(OUT, ".gitignore"), "w") as f:
        f.write("*\n")
    passed = failed = skipped = 0
    for name, steps in parts.items():
        for i, step in enumerate(steps):
            label = f"{name}, step {i + 1}: " + " ".join(f"{k} {v}".strip() for k, v in step.items())
            try:
                do(step, plan.get("app", ""))
            except Wrong as e:
                left = len(steps) - i - 1
                print(f"FAIL {label}: {e}" + (f" ({left} steps after it are skipped)" if left else ""), flush=True)
                picture(f"failed {name} {i + 1}")
                failed, skipped = failed + 1, skipped + left
                break
            passed += 1
            print(f"PASS {label}", flush=True)
        else:
            picture(f"{name} end")
    print(f"{passed} passed, {failed} failed, {skipped} skipped")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    try:
        main()
    except Wrong as e:
        sys.exit(f"FAIL {e}")
