"""Turns the text written by pictures-to-log.ps1 back into pictures: pictures-from-log.py LOG FOLDER"""

import base64
import pathlib
import re
import sys

folder = pathlib.Path(sys.argv[2])
folder.mkdir(parents=True, exist_ok=True)
pictures = {}
name = None
for line in open(sys.argv[1], encoding="utf-8", errors="replace"):
    if found := re.search(r"PICTURE ([\w-]+) (\d+)\s*$", line):
        name = found[1]
        pictures[name] = (int(found[2]), [])
    elif name and (found := re.search(r"DATA ([A-Za-z0-9+/=]+)\s*$", line)):
        pictures[name][1].append(found[1])
for name, (length, parts) in pictures.items():
    text = "".join(parts)
    print(name, "ok" if len(text) == length else f"incomplete: {len(text)} of {length}")
    (folder / f"{name}.jpg").write_bytes(base64.b64decode(text + "=" * (-len(text) % 4)))
