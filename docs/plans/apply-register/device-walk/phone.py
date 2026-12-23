"""Phone helper for the walk (local only): screenshot + UI tree of the Dev app over adb.

  python -I phone.py dump <name>        screenshot to shots/<name>.png and list labelled nodes with tap centres
  python -I phone.py tap <x> <y>        tap
  python -I phone.py tapt "<text>"      tap the first node whose text or content-desc contains <text>
  python -I phone.py text "<string>"    type into the focused field (adb input text, escaped)
  python -I phone.py key <code>         keyevent (4 back, 66 enter)
"""
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET

sys.stdout.reconfigure(encoding="utf-8")
SERIAL = "RFCX20TNHNT"
SHOTS = "C:/Users/Alpha/AppData/Local/Temp/claude/s/509960027295/scratchpad/shots"


def adb(*args, binary=False):
    out = subprocess.run(["adb", "-s", SERIAL, *args], capture_output=True, check=False)
    return out.stdout if binary else out.stdout.decode("utf-8", "replace")


def nodes():
    adb("shell", "uiautomator", "dump", "/sdcard/ui.xml")
    xml = adb("exec-out", "cat", "/sdcard/ui.xml")
    root = ET.fromstring(xml[xml.index("<?xml"):] if "<?xml" in xml else xml)
    found = []
    for n in root.iter("node"):
        label = (n.get("text") or "") or (n.get("content-desc") or "")
        b = re.findall(r"\d+", n.get("bounds", ""))
        if len(b) != 4:
            continue
        x1, y1, x2, y2 = map(int, b)
        cls = n.get("class", "").split(".")[-1]
        editable = cls == "EditText"
        if not label.strip() and not editable and n.get("clickable") != "true":
            continue
        found.append({"label": label.replace("\n", " / "), "cls": cls, "x": (x1 + x2) // 2, "y": (y1 + y2) // 2,
                      "clickable": n.get("clickable") == "true", "focused": n.get("focused") == "true",
                      "box": (x1, y1, x2, y2)})
    return found


def dump(name):
    with open(f"{SHOTS}/{name}.png", "wb") as f:
        f.write(adb("exec-out", "screencap", "-p", binary=True))
    print(f"SHOT: {SHOTS}/{name}.png")
    for n in nodes():
        flags = ("C" if n["clickable"] else "-") + ("F" if n["focused"] else "-")
        print(f'{flags} {n["cls"]:<14} ({n["x"]:>4},{n["y"]:>4})  {n["label"][:110]}')


def tap_text(text):
    for n in nodes():
        if text.lower() in n["label"].lower():
            adb("shell", "input", "tap", str(n["x"]), str(n["y"]))
            print(f'tapped "{n["label"][:60]}" at ({n["x"]},{n["y"]})')
            return 0
    print(f'no node with "{text}"')
    return 1


def type_text(s):
    # adb input text: %s is a space; shell metacharacters are escaped.
    esc = ""
    for ch in s:
        if ch == " ":
            esc += "%s"
        elif ch in "\\'\"`$&|;<>()*?#~!{}[]":
            esc += "\\" + ch
        else:
            esc += ch
    for i in range(0, len(esc), 200):
        adb("shell", "input", "text", esc[i:i + 200])
        time.sleep(0.05)


if __name__ == "__main__":
    cmd, *rest = sys.argv[1:]
    if cmd == "dump":
        dump(rest[0] if rest else "phone")
    elif cmd == "full":
        for n in nodes():
            print(f"({n['x']},{n['y']}) box={n['box']} {n['label']}")
    elif cmd == "tap":
        adb("shell", "input", "tap", rest[0], rest[1])
    elif cmd == "tapt":
        sys.exit(tap_text(rest[0]))
    elif cmd == "text":
        type_text(rest[0])
    elif cmd == "key":
        adb("shell", "input", "keyevent", rest[0])
