#!/usr/bin/env python3
"""The release page's notes: a « Download » list first, one line per system with its packages,
then the version's notes (the tag's message). The page lists every file of the release,
appcast.xml and the signatures included: the list says which one to take. The update notices
(update_manifests.py) keep the notes alone.

usage: download_links.py <dist> <tag> <owner/repo> <notes.md> <out.md>
"""

import sys
from pathlib import Path

# (system, what to say about it, [(suffix, label or None for the file's name)]), in this order.
SYSTEMS = [
    ("Mac", "Apple silicon, macOS 26 or later", [("_aarch64.dmg", None)]),
    ("Windows", "64-bit", [("_x64-setup.exe", None), ("_fr-FR.msi", ".msi")]),
    ("Linux", "x86-64", [(".AppImage", "AppImage"), (".deb", ".deb")]),
]


def links(files: list[str], tag: str, repo: str) -> str:
    lines = ["**Download**", ""]
    for system, detail, kinds in SYSTEMS:
        found = []
        for suffix, label in kinds:
            for name in sorted(files):
                if name.endswith(suffix):
                    url = f"https://github.com/{repo}/releases/download/{tag}/{name}"
                    found.append(f"[{label or name}]({url})")
        if not found:
            continue
        line = f"- **{system}** ({detail}): " + " or ".join(found)
        if system == "Mac":
            line += ". Open it and drag Mirador to Applications"
        lines.append(line + ".")
    lines += ["", "Mirador then updates itself.", "", "---", "", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    dist, tag, repo, notes, out = sys.argv[1:]
    files = [path.name for path in Path(dist).iterdir() if path.is_file()]
    Path(out).write_text(links(files, tag, repo) + Path(notes).read_text())
