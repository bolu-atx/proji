#!/usr/bin/env python3
"""Checks a packaged macOS release of proji. Standard library only.

    python3 -I scripts/check-bundle.py [--id BUNDLE_ID] PROJI.APP

It reads the bundle and NEVER starts anything in it. BUNDLE_ID defaults to
com.boluatx.proji. The name and version must equal the ones in nsh.json
(found beside this script's folder).

Identity and layout checks (each failure names the file and the kind):

    the ID in Contents/Info.plist and in Resources/nsh/app.json
    the name and version in app.json against nsh.json
    an icon that exists: the file that Info.plist's CFBundleIconFile or
        CFBundleIconName names (in Resources, with or without .icns), else
        any .icns file in Resources (NSH 0.7.2 writes AppIcon.icns)
    no update source: no nsh-updater.json anywhere in the bundle
    no dataDir or logDir in app.json (data must follow the bundle ID)
    no URL scheme but proji (CFBundleURLTypes in Info.plist claims only proji)
    no symlink that points outside the bundle (broken links fail too)
    the program (Info.plist's CFBundleExecutable in Contents/MacOS) is a
        plain executable file, not a symlink

Content scan over every file in the bundle (never prints a secret or an
address, only the file and the kind):

    credentials.json or config.toml anywhere: forbidden names
    *.sqlite*, incl. -journal/-wal/-shm: a database shipped by mistake
    a file whose name holds "fixture" or "mock": test data shipped by
        mistake (a release file that truly needs such a name gets an
        explicit exception here, not a rename of the rule)
    the text JIRA_TOKEN in any file (text or binary)
    a fake test token (FAKE followed by token characters) in any file
    "/Users/" in a text file: a developer path baked into the release.
        Binaries may hold build paths: those are only a note with a count
    an email address in a .json/.js/.mjs/.cjs/.txt file that is not an
        example or test address. Skipped: LICENSE*/license* files and
        anything under a fonts/ folder (licenses name authors; fonts are
        binary and carry foundry names), and addresses whose domain is
        example.*, *.test, *.invalid or *.localhost, or whose local part
        is example/test. A skipped count prints as a note.

Text means: no NUL byte in the first 8 KB and UTF-8 decodable. Everything
else is binary.

Exit 0 when the bundle is clean, 1 with every problem listed, 2 on a usage
or read error.
"""
import json
import os
import re
import sys
from plistlib import load as load_plist

DEFAULT_ID = "com.boluatx.proji"

FAKE_RE = re.compile(rb"FAKE[^\s\"'<>]{3,}")
EMAIL_RE = re.compile(
    r"[A-Za-z0-9._+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+"
)
USER_PATH = b"/Users/"
TOKEN_WORD = b"JIRA_TOKEN"
FORBIDDEN_NAMES = ("credentials.json", "config.toml")
SQLITE_SUFFIXES = (".sqlite", ".sqlite3", ".sqlite-journal",
                    ".sqlite-wal", ".sqlite-shm")
EMAIL_EXTS = (".json", ".js", ".mjs", ".cjs", ".txt")
SKIP_EMAIL_DIRS = ("fonts",)
EXAMPLE_DOMAINS = ("example.com", "example.net", "example.org")


def fail(text):
    print(f"error: {text}", file=sys.stderr)
    return 2



def only_proji_scheme(plist):
    """True if Info.plist claims no URL scheme, or only proji (the proji://issue/KEY links)."""
    types = plist.get("CFBundleURLTypes", [])
    if not isinstance(types, list):
        return False
    for entry in types:
        schemes = entry.get("CFBundleURLSchemes") if isinstance(entry, dict) else None
        if not isinstance(schemes, list) or any(scheme != "proji" for scheme in schemes):
            return False
    return True

class Checker:
    def __init__(self, app):
        self.app = app
        self.real = os.path.realpath(app)
        self.problems = []
        self.notes = []
        self.binary_user_paths = 0
        self.skipped_addresses = 0

    def bad(self, rel, kind):
        self.problems.append(f"error: {rel}: {kind}")

    def rel(self, path):
        return os.path.relpath(path, self.app)

    def is_text(self, data):
        if b"\x00" in data[:8192]:
            return False
        try:
            data.decode("utf-8")
            return True
        except UnicodeDecodeError:
            return False

    def is_example_address(self, addr):
        local, _, domain = addr.partition("@")
        domain = domain.lower()
        if domain in EXAMPLE_DOMAINS:
            return True
        if domain.startswith("example"):
            return True
        if domain.endswith((".test", ".invalid", ".localhost", ".example")):
            return True
        if local.lower() in ("example", "test"):
            return True
        if "example" in local.lower():
            return True
        return False

    def check_identity(self, want_id, want_name, want_version):
        try:
            with open(os.path.join(self.real, "Contents", "Info.plist"), "rb") as h:
                plist = load_plist(h)
        except (OSError, ValueError):
            self.bad("Contents/Info.plist", "cannot be read")
            return None
        try:
            with open(os.path.join(self.real, "Contents", "Resources",
                                   "nsh", "app.json"), encoding="utf-8") as h:
                info = json.load(h)
        except (OSError, ValueError):
            self.bad("Contents/Resources/nsh/app.json", "cannot be read")
            return None
        if not isinstance(plist, dict) or not isinstance(info, dict):
            self.bad("Contents/Info.plist+app.json", "not key-value maps")
            return None
        if plist.get("CFBundleIdentifier") != want_id:
            self.bad("Contents/Info.plist",
                     f"CFBundleIdentifier is not {want_id}")
        if info.get("id") != want_id:
            self.bad("Contents/Resources/nsh/app.json",
                     f"id is not {want_id}")
        if info.get("name") != want_name:
            self.bad("Contents/Resources/nsh/app.json",
                     "name differs from nsh.json")
        if str(info.get("version")) != str(want_version):
            self.bad("Contents/Resources/nsh/app.json",
                     "version differs from nsh.json")
        for key in ("dataDir", "logDir"):
            if key in info:
                self.bad("Contents/Resources/nsh/app.json",
                         f"holds {key}")
        if not only_proji_scheme(plist):
            self.bad("Contents/Info.plist", "registers URL schemes other than proji")

        exe = plist.get("CFBundleExecutable", "")
        if not isinstance(exe, str) or not exe or "/" in exe or exe.startswith("."):
            self.bad("Contents/Info.plist", "has no usable CFBundleExecutable")
        else:
            program = os.path.join(self.real, "Contents", "MacOS", exe)
            if os.path.islink(program):
                self.bad(os.path.join("Contents", "MacOS", exe),
                         "program is a symlink")
            elif not os.path.isfile(program):
                self.bad(os.path.join("Contents", "MacOS", exe),
                         "program is not a file")
            elif not os.access(program, os.X_OK):
                self.bad(os.path.join("Contents", "MacOS", exe),
                         "program is not executable")

        icon = plist.get("CFBundleIconFile") or plist.get("CFBundleIconName") or ""
        res = os.path.join(self.real, "Contents", "Resources")
        found = False
        if isinstance(icon, str) and icon:
            for cand in (icon, icon + ".icns"):
                if os.path.isfile(os.path.join(res, cand)):
                    found = True
        if not found:
            try:
                found = any(n.endswith(".icns") and os.path.isfile(os.path.join(res, n))
                            for n in os.listdir(res))
            except OSError:
                found = False
        if not found:
            self.bad("Contents/Resources", "no icon file found")
        return plist

    def check_tree(self):
        for dirpath, dirnames, filenames in os.walk(self.app, followlinks=False):
            dirnames.sort()
            for name in sorted(dirnames):
                path = os.path.join(dirpath, name)
                if os.path.islink(path):
                    target = os.path.realpath(path)
                    rel = self.rel(path)
                    if not os.path.exists(path):
                        self.bad(rel, "broken symlink")
                    elif target != self.real and not target.startswith(self.real + os.sep):
                        self.bad(rel, "symlink points outside the bundle")
            for name in sorted(filenames):
                path = os.path.join(dirpath, name)
                rel = self.rel(path)
                if os.path.islink(path):
                    target = os.path.realpath(path)
                    if not os.path.exists(path):
                        self.bad(rel, "broken symlink")
                    elif target != self.real and not target.startswith(self.real + os.sep):
                        self.bad(rel, "symlink points outside the bundle")
                    continue
                low = name.lower()
                if low in FORBIDDEN_NAMES:
                    self.bad(rel, f"forbidden file name {name}")
                if low.endswith(SQLITE_SUFFIXES):
                    self.bad(rel, "sqlite database in the bundle")
                if low == "nsh-updater.json":
                    self.bad(rel, "update source in the bundle")
                if "fixture" in low or "mock" in low:
                    self.bad(rel, "fixture or mock file in the bundle")
                try:
                    with open(path, "rb") as h:
                        data = h.read()
                except OSError:
                    self.bad(rel, "cannot be read")
                    continue
                if TOKEN_WORD in data:
                    self.bad(rel, "holds JIRA_TOKEN")
                if FAKE_RE.search(data):
                    self.bad(rel, "holds a fake test token")
                text = self.is_text(data)
                if USER_PATH in data:
                    if text:
                        self.bad(rel, "holds a /Users/ path")
                    else:
                        self.binary_user_paths += 1
                if text and name.lower().endswith(EMAIL_EXTS):
                    base = os.path.basename(path)
                    parts = set(rel.split(os.sep))
                    if base.startswith(("LICENSE", "license")):
                        continue
                    if parts & set(SKIP_EMAIL_DIRS):
                        self.skipped_addresses += len(EMAIL_RE.findall(
                            data.decode("utf-8", "replace")))
                        continue
                    for addr in EMAIL_RE.findall(data.decode("utf-8", "replace")):
                        if self.is_example_address(addr):
                            self.skipped_addresses += 1
                        else:
                            self.bad(rel, "holds an email address")
                            break

    def run(self, want_id, want_name, want_version):
        if os.path.islink(self.app) or not self.app.endswith(".app"):
            return fail("the bundle is not a plain .app folder")
        if not os.path.isdir(self.app):
            return fail("the bundle folder does not exist")
        self.check_identity(want_id, want_name, want_version)
        self.check_tree()
        if self.binary_user_paths:
            n = self.binary_user_paths
            self.notes.append(
                f"note: {n} binary file(s) hold /Users/ paths (build paths)")
        if self.skipped_addresses:
            self.notes.append(
                f"note: skipped {self.skipped_addresses} example/test address(es)")
        for line in self.notes:
            print(line)
        for line in self.problems:
            print(line, file=sys.stderr)
        if self.problems:
            print(f"error: {len(self.problems)} problem(s) in {self.app}",
                  file=sys.stderr)
            return 1
        print(f"ok: {self.app} is clean")
        return 0


def main(argv):
    want_id = DEFAULT_ID
    rest = []
    i = 0
    while i < len(argv):
        if argv[i] == "--id" and i + 1 < len(argv):
            want_id = argv[i + 1]
            i += 2
        else:
            rest.append(argv[i])
            i += 1
    if len(rest) != 1:
        print("usage: check-bundle.py [--id BUNDLE_ID] PROJI.APP",
              file=sys.stderr)
        return 2
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    try:
        with open(os.path.join(root, "nsh.json"), encoding="utf-8") as h:
            manifest = json.load(h)
        want_name = manifest["name"]
        want_version = manifest["version"]
    except (OSError, ValueError, KeyError) as e:
        return fail(f"cannot read nsh.json: {e}")
    checker = Checker(rest[0])
    return checker.run(want_id, want_name, want_version)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
