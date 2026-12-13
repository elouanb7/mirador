#!/usr/bin/env python3
"""The two update notices of a release, written from its packages by the « Brouillon de la
version » job (.github/workflows/packages.yml):

- appcast.xml for Sparkle, on the Mac (apps/macos/Sources/Mirador/System/AppUpdater.swift): the
  disk image, its EdDSA signature (checked here against Info.plist's SUPublicEDKey) and the notes;
- latest.json for Tauri's updater, on Windows and Linux (apps/desktop/src-tauri/src/updates.rs):
  each installer and its signature.

Both apps read them at releases/latest/download/, so a version is offered once its draft is
published.

usage: update_manifests.py <dist> <version> <tag> <owner/repo> <notes.md>
"""

import datetime
import email.utils
import html
import json
import plistlib
import re
import subprocess
import sys
import tempfile
import urllib.parse
from base64 import b64decode
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
INFO_PLIST = ROOT / "apps/macos/Info.plist"
# Ed25519 public key, DER prefix of SubjectPublicKeyInfo (RFC 8410) before the 32 raw bytes.
ED25519_DER_PREFIX = bytes.fromhex("302a300506032b6570032100")

# Tauri's targets, `{os}-{arch}-{installer}`: the app looks for its own installer first, then
# `{os}-{arch}`. Windows falls back on the NSIS installer; Linux has no fallback, so an AppImage
# is never handed to dpkg.
TAURI_TARGETS = [
    ("-setup.exe.sig", ["windows-x86_64-nsis", "windows-x86_64"]),
    (".msi.sig", ["windows-x86_64-msi"]),
    (".AppImage.sig", ["linux-x86_64-appimage"]),
    (".deb.sig", ["linux-x86_64-deb"]),
]
# A release without these would leave people without updates.
REQUIRED_TARGETS = ["windows-x86_64-nsis", "linux-x86_64-appimage"]


def fail(message: str) -> None:
    print(f"::error::{message}", file=sys.stderr)
    sys.exit(1)


def download_url(repo: str, tag: str, name: str) -> str:
    return f"https://github.com/{repo}/releases/download/{tag}/{urllib.parse.quote(name)}"


def notes_html(notes: str) -> str:
    """The notes (Markdown from the tag's message) as the little HTML Sparkle shows: paragraphs
    and « - » lists."""
    out, items = [], []

    def flush() -> None:
        if items:
            out.append("<ul>" + "".join(f"<li>{item}</li>" for item in items) + "</ul>")
            items.clear()

    for block in re.split(r"\n\s*\n", notes.strip()):
        for line in block.splitlines():
            text = html.escape(line.strip())
            if re.match(r"^[-*] ", line.strip()):
                items.append(text[2:])
            elif text:
                flush()
                out.append(f"<p>{text}</p>")
        flush()
    return "\n".join(out)


def verify_ed25519(public_key_b64: str, data: Path, signature_b64: str) -> bool:
    with tempfile.TemporaryDirectory() as work:
        pem = Path(work) / "public.der"
        pem.write_bytes(ED25519_DER_PREFIX + b64decode(public_key_b64))
        sig = Path(work) / "signature"
        sig.write_bytes(b64decode(signature_b64))
        result = subprocess.run(
            ["openssl", "pkeyutl", "-verify", "-pubin", "-keyform", "DER", "-inkey", str(pem),
             "-rawin", "-in", str(data), "-sigfile", str(sig)],
            capture_output=True,
            text=True,
        )
        return result.returncode == 0


def appcast(dist: Path, version: str, tag: str, repo: str, notes: str, public_key: str) -> str:
    dmg = dist / f"Mirador_{version}_aarch64.dmg"
    signed = dist / f"{dmg.name}.edsig"
    if not dmg.is_file() or not signed.is_file():
        fail(f"{dmg.name} and its signature ({signed.name}) are needed for the Mac's updates")
    found = re.search(r'sparkle:edSignature="([^"]+)"\s+length="(\d+)"', signed.read_text())
    if not found:
        fail(f"{signed.name} does not hold sign_update's « sparkle:edSignature=… length=… »")
    signature, length = found.group(1), found.group(2)
    if int(length) != dmg.stat().st_size:
        fail(f"{signed.name} gives {length} bytes, {dmg.name} has {dmg.stat().st_size}")
    if not verify_ed25519(public_key, dmg, signature):
        fail(f"{dmg.name}'s signature does not match SUPublicEDKey: the Mac would refuse the update")

    info = plistlib.loads(INFO_PLIST.read_bytes())
    minimum = info["LSMinimumSystemVersion"]
    date = email.utils.format_datetime(datetime.datetime.now(datetime.timezone.utc))
    release_page = f"https://github.com/{repo}/releases/tag/{tag}"
    description = notes_html(notes) or f'<p><a href="{release_page}">{html.escape(release_page)}</a></p>'
    return f"""<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>Mirador</title>
    <link>https://github.com/{repo}/releases</link>
    <item>
      <title>Mirador {html.escape(version)}</title>
      <pubDate>{date}</pubDate>
      <sparkle:version>{html.escape(version)}</sparkle:version>
      <sparkle:shortVersionString>{html.escape(version)}</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>{html.escape(minimum)}</sparkle:minimumSystemVersion>
      <sparkle:fullReleaseNotesLink>{release_page}</sparkle:fullReleaseNotesLink>
      <description><![CDATA[{description.replace("]]>", "]]&gt;")}]]></description>
      <enclosure url="{download_url(repo, tag, dmg.name)}" length="{length}" type="application/octet-stream" sparkle:edSignature="{signature}"/>
    </item>
  </channel>
</rss>
"""


def latest_json(dist: Path, version: str, tag: str, repo: str, notes: str) -> str:
    platforms = {}
    for sig in sorted(dist.glob("*.sig")):
        for suffix, targets in TAURI_TARGETS:
            if sig.name.endswith(suffix):
                package = sig.with_suffix("")
                if not package.is_file():
                    fail(f"{sig.name} without {package.name}")
                entry = {"signature": sig.read_text().strip(), "url": download_url(repo, tag, package.name)}
                for target in targets:
                    platforms.setdefault(target, entry)
    missing = [target for target in REQUIRED_TARGETS if target not in platforms]
    if missing:
        fail(f"no signed package for {', '.join(missing)} (TAURI_SIGNING_PRIVATE_KEY set?)")
    now = datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0)
    return json.dumps(
        {
            "version": version,
            "notes": notes.strip(),
            "pub_date": now.isoformat().replace("+00:00", "Z"),
            "platforms": platforms,
        },
        ensure_ascii=False,
        indent=2,
    ) + "\n"


def main() -> None:
    if len(sys.argv) != 6:
        fail(__doc__.strip().splitlines()[-1])
    dist, version, tag, repo = Path(sys.argv[1]), sys.argv[2], sys.argv[3], sys.argv[4]
    notes_file = Path(sys.argv[5])
    notes = notes_file.read_text() if notes_file.is_file() else ""
    public_key = plistlib.loads(INFO_PLIST.read_bytes())["SUPublicEDKey"]
    (dist / "appcast.xml").write_text(appcast(dist, version, tag, repo, notes, public_key))
    (dist / "latest.json").write_text(latest_json(dist, version, tag, repo, notes))
    print((dist / "appcast.xml").read_text())
    print((dist / "latest.json").read_text())


if __name__ == "__main__":
    main()
