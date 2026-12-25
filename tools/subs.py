"""Extract the clean dialogue track from MKVs into sidecar VTT files.

The ASS tracks mix real dialogue (styles starting with "Default") with tens of
thousands of OP/ED karaoke events. ffmpeg's ASS->WebVTT conversion keeps them
all, producing single-letter cues and raw drawing code, so filter by style here.

usage: python subs.py <folder>
"""

import glob
import os
import re
import subprocess
import sys

TRACK = 7  # [Tenrai-Sensei] No Honorifics
STYLE_PREFIX = "default"

TIME = re.compile(r"(\d+):(\d{2}):(\d{2})[.:](\d{1,3})")
DRAWING = re.compile(r"\\p[1-9]")


def parse_time(s):
    h, m, sec, frac = TIME.match(s.strip()).groups()
    return int(h) * 3600000 + int(m) * 60000 + int(sec) * 1000 + int(frac.ljust(3, "0")[:3])


def fmt_time(ms):
    h, ms = divmod(ms, 3600000)
    m, ms = divmod(ms, 60000)
    s, ms = divmod(ms, 1000)
    return f"{h:02d}:{m:02d}:{s:02d}.{ms:03d}"


def clean(text):
    text = re.sub(r"\{[^}]*\}", "", text)
    text = text.replace("\\N", "\n").replace("\\n", "\n").replace("\\h", " ")
    text = text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
    return text.strip()


def convert(mkv):
    out = os.path.splitext(mkv)[0] + ".vtt"
    ass = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", mkv, "-map", f"0:{TRACK}", "-f", "ass", "-"],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    ).stdout

    cues, dropped = [], 0
    for line in ass.splitlines():
        if not line.startswith("Dialogue:"):
            continue
        parts = line[len("Dialogue:"):].split(",", 9)
        if len(parts) < 10:
            continue
        start, end, style, text = parts[1], parts[2], parts[3], parts[9]
        if not style.strip().lower().startswith(STYLE_PREFIX) or DRAWING.search(text):
            dropped += 1
            continue
        body = clean(text)
        if not body:
            dropped += 1
            continue
        cues.append((parse_time(start), parse_time(end), body))

    cues.sort()
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        f.write("WEBVTT\n\n")
        for start, end, body in cues:
            f.write(f"{fmt_time(start)} --> {fmt_time(end)}\n{body}\n\n")
    print(f"{os.path.basename(mkv)} -> {len(cues)} cues, dropped {dropped}, {os.path.getsize(out) // 1024} KB")


def main(folder):
    files = sorted(glob.glob(os.path.join(folder, "*.mkv")))
    if not files:
        sys.exit(f"no .mkv files in {folder}")
    for mkv in files:
        convert(mkv)


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else ".")
