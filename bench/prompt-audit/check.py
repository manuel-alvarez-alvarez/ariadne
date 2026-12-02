"""Check the public files of the prompt audit.

The full report holds session ids and session text, so it stays outside Git.
This check fails where a public file of this directory carries an id of an
Ariadne row, an ACP session id, or a relative link that does not resolve.

Run from the repository root:

    python3 bench/prompt-audit/check.py
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent

# An Ariadne id is a lowercase ULID: 26 characters, starting with `01`.
ULID = re.compile(r"\b01[0-9a-hjkmnp-tv-z]{24}\b")
# An ACP session id is a UUID.
UUID = re.compile(
    r"\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b"
)
LINK = re.compile(r"\]\(([^)#\s]+)(?:#[^)]*)?\)")


def problems(path):
    text = path.read_text(encoding="utf-8")
    for number, line in enumerate(text.splitlines(), start=1):
        for pattern, what in ((ULID, "an Ariadne id"), (UUID, "a session id")):
            match = pattern.search(line)
            if match:
                yield f"{path.name}:{number}: {what}: {match.group(0)}"
        if path.suffix != ".md":
            continue
        for target in LINK.findall(line):
            if "://" in target or target.startswith("mailto:"):
                continue
            if not (path.parent / target).exists():
                yield f"{path.name}:{number}: no file at link {target}"


def main():
    found = [
        problem
        for path in sorted(ROOT.iterdir())
        if path.is_file() and path.name != Path(__file__).name
        for problem in problems(path)
    ]
    for problem in found:
        print(problem)
    if found:
        return 1
    print("prompt-audit public files: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
