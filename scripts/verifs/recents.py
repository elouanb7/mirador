#!/usr/bin/env python3
"""Vérification 5 : liste les projets récents de Cursor, VS Code et Claude Code.

Lecture seule : la base de l'éditeur est copiée dans un dossier temporaire avant d'être lue.
    python3 scripts/verifs/recents.py
"""
import json, os, shutil, sqlite3, tempfile
from pathlib import Path
from urllib.parse import unquote, urlparse

HOME = Path.home()
EDITORS = {
    "Cursor": HOME / "Library/Application Support/Cursor/User/globalStorage/state.vscdb",
    "VS Code": HOME / "Library/Application Support/Code/User/globalStorage/state.vscdb",
}


def to_path(uri):
    u = urlparse(uri)
    return unquote(u.path) if u.scheme == "file" else f"[{u.scheme}] {uri}"


def editor_recents(db):
    with tempfile.TemporaryDirectory() as tmp:
        copy = Path(tmp) / "state.vscdb"
        shutil.copy2(db, copy)
        for ext in ("-wal", "-shm"):
            if Path(str(db) + ext).exists():
                shutil.copy2(str(db) + ext, str(copy) + ext)
        con = sqlite3.connect(f"file:{copy}?mode=ro", uri=True)
        row = con.execute(
            "SELECT value FROM ItemTable WHERE key = 'history.recentlyOpenedPathsList'"
        ).fetchone()
        con.close()
    if not row:
        return None
    out = []
    for e in json.loads(row[0]).get("entries", []):
        if "folderUri" in e:
            out.append(("dossier", to_path(e["folderUri"])))
        elif "workspace" in e:
            out.append(("workspace", to_path(e["workspace"].get("configPath", ""))))
        elif "fileUri" in e:
            out.append(("fichier", to_path(e["fileUri"])))
    return out


for name, db in EDITORS.items():
    print(f"\n== {name} ==")
    if not db.exists():
        print("  base absente :", db)
        continue
    items = editor_recents(db)
    if items is None:
        print("  clé history.recentlyOpenedPathsList absente")
        continue
    kinds = {}
    for kind, p in items:
        kinds[kind] = kinds.get(kind, 0) + 1
    print("  ", kinds)
    for kind, p in items:
        if kind != "fichier":
            print(f"  {kind:9} {p}")

print("\n== Claude Code ==")
projects = HOME / ".claude/projects"
if projects.exists():
    print(f"  ~/.claude/projects : {len(list(projects.iterdir()))} dossiers")
cfg = HOME / ".claude.json"
if cfg.exists():
    keys = list(json.loads(cfg.read_text()).get("projects", {}).keys())
    print(f"  ~/.claude.json projects : {len(keys)} chemins")
    for k in keys[:50]:
        print("  ", k)
