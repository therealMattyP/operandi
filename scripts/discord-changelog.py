#!/usr/bin/env python3
"""Posts one version's CHANGELOG.md section to Discord.

    scripts/discord-changelog.py v0.1.2            post (needs DISCORD_WEBHOOK_URL)
    scripts/discord-changelog.py v0.1.2 --dry-run  print what would be sent

.github/workflows/discord-changelog.yml runs it when a release is
published. It looks for the heading `## 0.1.2` (anything after the number,
like the date, is fine) and sends the lines up to the next `## ` heading.
If the section is missing or empty it stops with an error and sends
nothing, so a forgotten `scripts/notes.py release` shows up as a failed
run instead of an empty post.

Discord allows 4096 characters per embed and 6000 per message, so a long
section is split between bullet points over several messages. Only the
standard library, so it runs on any machine with Python 3.
"""
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request

EMBED_LIMIT = 3900  # below Discord's 4096, room for a "(continued)" line
COLOUR = 0x5B8DEF


def section(changelog, version):
    """The body under `## <version>` up to the next `## `, or None."""
    lines = changelog.splitlines()
    head = re.compile(r"^##\s+v?" + re.escape(version) + r"(\s|$)")
    for i, line in enumerate(lines):
        if head.match(line):
            body = []
            for rest in lines[i + 1:]:
                if rest.startswith("## "):
                    break
                body.append(rest)
            return line[3:].strip(), "\n".join(body).strip()
    return None


def reflow(body):
    """Joins wrapped lines, so Discord shows one line per bullet."""
    out = []
    for line in body.splitlines():
        s = line.strip()
        if not s:
            if out and out[-1] != "":
                out.append("")
        elif re.match(r"^([-*+]|\d+\.)\s", s) or s.startswith("#") or not out or out[-1] == "":
            out.append(s)
        else:
            out[-1] += " " + s
    # One bullet list reads better without blank lines between items.
    text = "\n".join(out).strip()
    return re.sub(r"\n\n(?=[-*+] )", "\n", text)


def chunks(text, limit=EMBED_LIMIT):
    """Splits at bullet boundaries (or lines) so each part fits one embed."""
    parts, cur = [], ""
    for block in re.split(r"\n(?=[-*+] )", text):
        while len(block) > limit:  # one huge bullet: cut it at a line
            cut = block.rfind("\n", 0, limit)
            cut = cut if cut > 0 else block.rfind(" ", 0, limit)
            cut = cut if cut > 0 else limit
            if cur:
                parts.append(cur)
                cur = ""
            parts.append(block[:cut])
            block = block[cut:].lstrip()
        if cur and len(cur) + 1 + len(block) > limit:
            parts.append(cur)
            cur = block
        else:
            cur = f"{cur}\n{block}" if cur else block
    if cur:
        parts.append(cur)
    return parts


def payloads(version, heading, body, url):
    parts = chunks(reflow(body))
    out = []
    for n, part in enumerate(parts):
        embed = {"description": part, "color": COLOUR}
        if n == 0:
            embed["title"] = f"Operandi {heading}"
            if url:
                embed["url"] = url
        if len(parts) > 1:
            embed["footer"] = {"text": f"{n + 1}/{len(parts)}"}
        msg = {"embeds": [embed], "allowed_mentions": {"parse": []}}
        if n == 0:
            msg["content"] = f"**Operandi {version}** is out."
        out.append(msg)
    return out


def post(webhook, msg):
    data = json.dumps(msg).encode()
    for attempt in range(5):
        req = urllib.request.Request(
            webhook, data=data, method="POST",
            headers={"Content-Type": "application/json",
                     "User-Agent": "operandi-release-notes"})
        try:
            with urllib.request.urlopen(req, timeout=30):
                return
        except urllib.error.HTTPError as e:
            if e.code == 429 and attempt < 4:  # rate limited: wait as told
                wait = float(json.loads(e.read() or b"{}").get("retry_after", 2))
                time.sleep(min(wait, 30))
                continue
            sys.exit(f"Discord answered {e.code}: {e.read()[:300]!r}")


def main(argv):
    args = [a for a in argv if not a.startswith("--")]
    dry = "--dry-run" in argv
    if len(args) != 1:
        sys.exit(__doc__)
    tag = args[0]
    version = tag[1:] if tag.startswith("v") else tag
    path = os.environ.get("CHANGELOG", "CHANGELOG.md")
    with open(path, encoding="utf-8") as f:
        found = section(f.read(), version)
    if not found:
        sys.exit(f"No '## {version}' heading in {path}. Nothing was posted.")
    heading, body = found
    if not body:
        sys.exit(f"The '## {version}' section in {path} is empty. Nothing was posted.")
    url = os.environ.get("RELEASE_URL", "")
    msgs = payloads(version, heading, body, url)
    if dry:
        print(json.dumps(msgs, indent=2, ensure_ascii=False))
        return
    webhook = os.environ.get("DISCORD_WEBHOOK_URL", "")
    if not webhook:
        sys.exit("DISCORD_WEBHOOK_URL isn't set. Nothing was posted.")
    for msg in msgs:
        post(webhook, msg)
        time.sleep(1)
    print(f"Posted {version} to Discord in {len(msgs)} message(s).")


if __name__ == "__main__":
    main(sys.argv[1:])
