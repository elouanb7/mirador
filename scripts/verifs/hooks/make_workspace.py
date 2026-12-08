#!/usr/bin/env python3
"""Create a throwaway test workspace for the step 1 hook checks.

The folder lives in $TMPDIR, outside any git repository: Claude Code reads
.claude/settings.local.json from the repository root, so a folder inside a repo
would pick up the repo's file instead. ~/.claude/settings.json is never touched.

    python3 scripts/verifs/hooks/make_workspace.py <mode>
    modes: allow, deny, always, slow, ask, absent, http
"""
import json
import os
import shlex
import sys
import tempfile
from pathlib import Path

MODES = ("allow", "deny", "always", "slow", "ask", "absent", "http")
HTTP_URL = "http://127.0.0.1:59997/hook"  # nothing listens there: simulates Mirador closed

BASH_PROMPT = "Lance exactement cette commande avec l'outil Bash : perl -e 'print 6*7'"
ASK_PROMPT = (
    'Utilise l\'outil AskUserQuestion pour me poser une question : « Quelle couleur pour le bouton ? », '
    "avec deux options : Orange et Gris. Ne réponds pas à ma place, puis redis-moi la réponse reçue."
)


def main():
    if len(sys.argv) != 2 or sys.argv[1] not in MODES:
        sys.exit(f"usage: make_workspace.py <{'|'.join(MODES)}>")
    mode = sys.argv[1]
    hook_script = Path(__file__).resolve().parent / "test_hook.py"
    workspace = Path(tempfile.gettempdir()) / f"mirador-verif-{mode}"
    log_file = workspace / "hook-log.jsonl"
    (workspace / ".claude").mkdir(parents=True, exist_ok=True)

    if mode == "http":
        hook = {"type": "http", "url": HTTP_URL, "timeout": 30}
    else:
        command = " ".join(shlex.quote(p) for p in ("python3", "-I", str(hook_script), mode, str(log_file)))
        hook = {"type": "command", "command": command}
    matcher = "AskUserQuestion" if mode == "ask" else "Bash"
    settings = {
        # Local settings win over ~/.claude/settings.json: force the normal permission
        # flow even if the user's default mode is auto.
        "permissions": {"defaultMode": "default"},
        "hooks": {"PermissionRequest": [{"matcher": matcher, "hooks": [hook]}]},
    }
    (workspace / ".claude" / "settings.local.json").write_text(json.dumps(settings, indent=2) + "\n")

    print(f"Workspace: {workspace}")
    print(f"Open it:   cursor {shlex.quote(str(workspace))}")
    print(f"Prompt:    {ASK_PROMPT if mode == 'ask' else BASH_PROMPT}")
    if mode != "http":
        print(f"Hook log:  {log_file}")
    print(f"Clean up:  rm -rf {shlex.quote(str(workspace))}")


if __name__ == "__main__":
    main()
