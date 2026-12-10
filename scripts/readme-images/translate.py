"""Puts the previews' invented sample data in English, in a copy of the repository.

The samples of `apps/macos/Sources/Mirador/Debug/` are written in French, like the app. The
README's pictures are in English: `samples.en.json` maps each French text of the pictures to its
English one, as it stands in the Swift code. Called by `run.sh`, never on the repository itself.

    python3 translate.py <copy of the repository>
"""

import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent

# A space as the samples write it: « 18,4 M », `\(space)`, `\u{a0}`.
SPACE = r"(?:\\\(space\)|\\u\{a0\}|[   ])"

# Figures the samples build in code, as the core writes them in English: 18.4M, 142k, ≈ $31.20.
CODE = {
    "RecapPreviews.swift": {
        '"\\(Int(millions.rounded())) M"': '"\\(Int(millions.rounded()))M"',
        '"\\(Int((millions * 1000).rounded())) k"': '"\\(Int((millions * 1000).rounded()))k"',
        'String(format: "%.1f M", millions).replacingOccurrences(of: ".", with: ",")': 'String(format: "%.1fM", millions)',
        '"≈ " + String(format: "%.2f $", dollars).replacingOccurrences(of: ".", with: ",")': '"≈ $" + String(format: "%.2f", dollars)',
        '"\\(minutes / 60) h \\(String(format: "%02d", minutes % 60))"': '"\\(minutes / 60)h \\(String(format: "%02d", minutes % 60))"',
    },
    "TimelinePreviews.swift": {
        '.replacingOccurrences(of: ".", with: ",") + "\\u{a0}M"': ' + "M"',
        '"\\(tokens / 1000)\\u{a0}k"': '"\\(tokens / 1000)k"',
    },
}


def figures(text: str) -> str:
    text = re.sub(rf"(\d+),(\d+){SPACE}\$", r"$\1.\2", text)
    text = re.sub(rf"(\d+),(\d+){SPACE}M\b", r"\1.\2M", text)
    return re.sub(rf"(\d+){SPACE}k\b", r"\1k", text)


def main() -> int:
    copy = Path(sys.argv[1]).resolve()
    if copy == REPO:
        print("translate.py works on a copy of the repository, not on the repository.", file=sys.stderr)
        return 2
    samples = json.loads((HERE / "samples.en.json").read_text(encoding="utf-8"))
    # The longest first: a short text may be part of a longer one.
    ordered = sorted(samples, key=len, reverse=True)
    unused = set(ordered)
    for path in sorted((copy / "apps/macos/Sources/Mirador/Debug").glob("*.swift")):
        text = path.read_text(encoding="utf-8")
        for french in ordered:
            if french in text:
                unused.discard(french)
                text = text.replace(french, samples[french])
        text = figures(text)
        for old, new in CODE.get(path.name, {}).items():
            if old not in text:
                print(f"warning: {path.name} no longer contains {old}", file=sys.stderr)
            text = text.replace(old, new)
        path.write_text(text, encoding="utf-8")
    for french in sorted(unused):
        print(f"warning: no longer in the samples: {french}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
