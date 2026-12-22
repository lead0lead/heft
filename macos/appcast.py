#!/usr/bin/env python3
"""Write the feed heft for Mac checks for updates, with one entry: this
version. The notes are its "### macOS" part of CHANGELOG.md, or all of its
section when there's no such part.

    macos/appcast.py VERSION IMAGE SIGNATURE >appcast.xml
"""
import email.utils
import pathlib
import re
import sys
from xml.sax.saxutils import escape, quoteattr

ROOT = pathlib.Path(__file__).resolve().parent.parent
REPOSITORY = "https://github.com/lead0lead/heft"


def notes(changelog, version):
    section = re.search(
        rf"^## \[{re.escape(version)}\].*?\n(.*?)(?=^## |\Z)", changelog, re.M | re.S)
    if not section:
        raise SystemExit(f"CHANGELOG.md has no section for {version}")
    mac = re.search(r"^### macOS\n(.*?)(?=^### |\Z)", section[1], re.M | re.S)
    return (mac or section)[1].strip()


def appcast(version, name, size, signature, text):
    url = f"{REPOSITORY}/releases/download/v{version}/{name}"
    return f"""<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>heft</title>
    <item>
      <title>heft {version}</title>
      <pubDate>{email.utils.formatdate()}</pubDate>
      <link>{REPOSITORY}/releases/tag/v{version}</link>
      <sparkle:version>{version}</sparkle:version>
      <sparkle:minimumSystemVersion>14.0</sparkle:minimumSystemVersion>
      <description sparkle:format="markdown">{escape(text)}</description>
      <enclosure url={quoteattr(url)} length="{size}" type="application/octet-stream"
        sparkle:edSignature={quoteattr(signature)}/>
    </item>
  </channel>
</rss>
"""


if __name__ == "__main__":
    version, image, signature = sys.argv[1:]
    image = pathlib.Path(image)
    text = notes((ROOT / "CHANGELOG.md").read_text(), version)
    print(appcast(version, image.name, image.stat().st_size, signature.strip(), text), end="")
