#!/usr/bin/env python3
"""Throwaway Claude Code hook for the step 1 checks (docs/verifications.md).

Wired by make_workspace.py into a test workspace's .claude/settings.local.json:
    python3 -I test_hook.py <mode> <log_file>

Modes:
    allow   PermissionRequest: allow once.
    deny    PermissionRequest: deny with a message Claude reads.
    always  PermissionRequest: allow and persist a rule (first addRules suggestion,
            else an exact-command rule in the project's .claude/settings.local.json).
    slow    PermissionRequest: wait 20 s, then allow. Shows what the editor does
            while a hook is pending, and what happens if you answer there first.
    ask     PermissionRequest on AskUserQuestion: answer each question with its
            last option.
    absent  Try a Unix socket that does not exist, then exit with no decision
            (what mirador-hook does when Mirador is closed).

Each call is appended to <log_file> as one JSON line.
"""
import json
import socket
import sys
import time

SLOW_SECONDS = 20
ABSENT_SOCKET = "/tmp/mirador-verif-absent.sock"


def decision(payload):
    return {"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": payload}}


def always_rule(data):
    for suggestion in data.get("permission_suggestions") or []:
        if suggestion.get("type") == "addRules":
            return suggestion
    command = data.get("tool_input", {}).get("command", "")
    return {
        "type": "addRules",
        "rules": [{"toolName": data.get("tool_name", "Bash"), "ruleContent": command}],
        "behavior": "allow",
        "destination": "localSettings",
    }


def answer_questions(tool_input):
    answers = {}
    for question in tool_input.get("questions", []):
        options = question.get("options") or []
        if options:
            answers[question["question"]] = options[-1]["label"]
    # Keep the original fields (questions included): updatedInput replaces the whole input.
    return dict(tool_input, answers=answers)


def main():
    mode, log_file = sys.argv[1], sys.argv[2]
    started = time.time()
    data = json.loads(sys.stdin.read() or "{}")
    output = None

    if mode == "allow":
        output = decision({"behavior": "allow"})
    elif mode == "deny":
        output = decision({"behavior": "deny", "message": "Refusé depuis Mirador (test)."})
    elif mode == "always":
        output = decision({"behavior": "allow", "updatedPermissions": [always_rule(data)]})
    elif mode == "slow":
        time.sleep(SLOW_SECONDS)
        output = decision({"behavior": "allow"})
    elif mode == "ask":
        output = decision({"behavior": "allow", "updatedInput": answer_questions(data.get("tool_input", {}))})
    elif mode == "absent":
        try:
            sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            sock.settimeout(0.2)
            sock.connect(ABSENT_SOCKET)
        except OSError:
            pass

    with open(log_file, "a") as log:
        log.write(json.dumps({
            "mode": mode,
            "started": started,
            "elapsed_ms": round((time.time() - started) * 1000, 1),
            "input": data,
            "output": output,
        }, ensure_ascii=False) + "\n")
    if output is not None:
        print(json.dumps(output, ensure_ascii=False))


if __name__ == "__main__":
    main()
