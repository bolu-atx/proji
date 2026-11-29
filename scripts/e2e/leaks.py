#!/usr/bin/env python3
"""Looks for the fake token, in every form, in files. Standard library only.

  leaks.py scan FIXTURE CONFIG [--skip FILE] TARGET...
  leaks.py redact FIXTURE CONFIG          (reads stdin, writes stdout)

FIXTURE is the mock's fixture (it holds the fake token and email). CONFIG is the
scenario's config.toml (its `email` is used too). TARGETs are files or folders.
The forms: the plain token, the percent-encoded token, and the Base64 of
`email:token` for each email, standard and URL-safe, with and without padding.

`scan` prints only WHICH form was found and in which file (a path relative to
the target), never a value. It exits 1 if it finds any. `redact` replaces every
form with <HIDDEN name>.
"""
import base64
import json
import re
import sys
import urllib.parse
from pathlib import Path


def forms(fixture_path, config_path):
    data = json.loads(Path(fixture_path).read_text())
    token = data["auth"]["token"]
    emails = {"fixture-email": data["auth"]["email"]}
    # A scenario with no config file (`config=none`) has no email of its own to check.
    config = Path(config_path)
    match = re.search(r'^\s*email\s*=\s*"([^"\n]*)"', config.read_text(), re.M) if config.is_file() else None
    if match:
        emails["config-email"] = match.group(1)
    found = {"plain": token, "percent": urllib.parse.quote(token, safe="")}
    for label, email in emails.items():
        raw = f"{email}:{token}".encode()
        std = base64.b64encode(raw).decode()
        url = base64.urlsafe_b64encode(raw).decode()
        found[f"b64-std-pad ({label})"] = std
        found[f"b64-std-nopad ({label})"] = std.rstrip("=")
        found[f"b64-url-pad ({label})"] = url
        found[f"b64-url-nopad ({label})"] = url.rstrip("=")
    return {name: value.encode() for name, value in found.items() if value}


def files_of(target):
    path = Path(target)
    if path.is_file():
        yield path, path.name
    elif path.is_dir():
        for item in sorted(path.rglob("*")):
            if item.is_file():
                yield item, str(item.relative_to(path))


def scan(args):
    if len(args) < 3:
        raise SystemExit("usage: leaks.py scan FIXTURE CONFIG [--skip FILE] TARGET...")
    fixture, config, rest = args[0], args[1], args[2:]
    skip = None
    if rest and rest[0] == "--skip":
        if len(rest) < 3:
            raise SystemExit("usage: leaks.py scan FIXTURE CONFIG [--skip FILE] TARGET...")
        skip = Path(rest[1]).resolve()
        rest = rest[2:]
    wanted = forms(fixture, config)
    bad = 0
    for target in rest:
        for path, label in files_of(target):
            if skip is not None and path.resolve() == skip:
                continue
            content = path.read_bytes()
            for name, value in wanted.items():
                if value in content:
                    print(f"LEAK: {label} holds the {name} form of the fake token")
                    bad = 1
    return bad


def redact(args):
    wanted = forms(args[0], args[1])
    data = sys.stdin.buffer.read()
    for name, value in wanted.items():
        data = data.replace(value, f"<HIDDEN {name}>".encode())
    sys.stdout.buffer.write(data)
    return 0


def main():
    if len(sys.argv) < 4 or sys.argv[1] not in ("scan", "redact"):
        raise SystemExit(__doc__)
    args = sys.argv[2:]
    raise SystemExit(scan(args) if sys.argv[1] == "scan" else redact(args))


if __name__ == "__main__":
    main()
