#!/usr/bin/env python3
"""Tests for scripts/check-bundle.py. Standard library only.

    python3 -I scripts/check-bundle-test.py

Builds minimal fake .app bundles in temporary folders and runs the
checker on them. Each test starts from a good bundle and breaks exactly
one rule, so it shows what the checker catches. To prove a test, break
the matching rule in scripts/check-bundle.py (for example, stop reading
CFBundleURLTypes) and see that test fail.

Not in the gate: the gate never packages the app. Run by hand.
"""
import contextlib
import importlib.util
import io
import json
import os
import plistlib
import shutil
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location(
    "check_bundle", os.path.join(HERE, "check-bundle.py"))
CHECK = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECK)

GOOD_ID = "com.boluatx.proji.local"
GOOD_MAIL = "release-e2e@example.test"
REAL_MAIL = "someone@somewhere.com"


def write_bundle(top, name="Good.app", exe="proji", icon="proji.icns",
                 bid=GOOD_ID, bname=None, bversion=None):
    """A bundle that passes. bname/bversion default to nsh.json."""
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    with open(os.path.join(root, "nsh.json"), encoding="utf-8") as h:
        manifest = json.load(h)
    app = os.path.join(top, name)
    macos = os.path.join(app, "Contents", "MacOS")
    res = os.path.join(app, "Contents", "Resources")
    nshdir = os.path.join(res, "nsh")
    os.makedirs(macos)
    os.makedirs(nshdir)
    plist = {
        "CFBundleIdentifier": bid,
        "CFBundleExecutable": exe,
        "CFBundleIconFile": icon,
    }
    with open(os.path.join(app, "Contents", "Info.plist"), "wb") as h:
        plistlib.dump(plist, h)
    with open(os.path.join(res, icon), "wb") as h:
        h.write(b"ICNS")
    program = os.path.join(macos, exe)
    with open(program, "wb") as h:
        h.write(b"ELF")
    os.chmod(program, 0o755)
    info = {"id": bid,
            "name": manifest["name"] if bname is None else bname,
            "version": manifest["version"] if bversion is None else bversion}
    with open(os.path.join(nshdir, "app.json"), "w", encoding="utf-8") as h:
        json.dump(info, h)
    return app


def run_checker(app, want_id=GOOD_ID):
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    with open(os.path.join(root, "nsh.json"), encoding="utf-8") as h:
        manifest = json.load(h)
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        code = CHECK.Checker(app).run(want_id, manifest["name"],
                                      manifest["version"])
    return code, out.getvalue(), err.getvalue()


def run_main(*argv):
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        code = CHECK.main(list(argv))
    return code, out.getvalue(), err.getvalue()


class BundleTest(unittest.TestCase):
    def setUp(self):
        self.top = tempfile.mkdtemp()

    def tearDown(self):
        shutil.rmtree(self.top, ignore_errors=True)

    def good(self, **kw):
        return write_bundle(self.top, **kw)

    def check_fails(self, app, *words, want_id=GOOD_ID):
        code, out, err = run_checker(app, want_id)
        self.assertEqual(code, 1, f"stdout={out!r} stderr={err!r}")
        for word in words:
            self.assertIn(word, err)
        return out, err

    def test_good_bundle_passes(self):
        code, out, err = run_checker(self.good())
        self.assertEqual(code, 0, f"stdout={out!r} stderr={err!r}")
        self.assertIn("is clean", out)

    def test_wrong_id_in_plist(self):
        app = self.good()
        self.rewrite_plist(app, {"CFBundleIdentifier": "com.example.other"})
        _, err = self.check_fails(app, "Info.plist", "CFBundleIdentifier")
        self.assertNotIn("com.example.other", err)

    def test_wrong_id_in_app_json(self):
        app = self.good(bid="com.example.other")
        self.check_fails(app, "app.json")

    def test_custom_id_option(self):
        app = self.good()
        code, _, _ = run_checker(app, want_id="com.example.other")
        self.assertEqual(code, 1)
        code, out, _ = run_checker(app, want_id=GOOD_ID)
        self.assertEqual(code, 0)

    def test_wrong_name(self):
        self.check_fails(self.good(bname="other"), "app.json", "name")

    def test_wrong_version(self):
        self.check_fails(self.good(bversion="9.9.9"), "app.json", "version")

    def test_data_dir(self):
        app = self.good()
        self.patch_app_json(app, {"dataDir": "/tmp/x"})
        self.check_fails(app, "app.json", "dataDir")

    def test_url_schemes(self):
        app = self.good()
        self.rewrite_plist(app, {"CFBundleURLTypes": [{"CFBundleURLName": "x", "CFBundleURLSchemes": ["proji", "other"]}]})
        self.check_fails(app, "Info.plist", "URL schemes")

    def test_url_type_without_schemes(self):
        app = self.good()
        self.rewrite_plist(app, {"CFBundleURLTypes": [{"CFBundleURLName": "x"}]})
        self.check_fails(app, "Info.plist", "URL schemes")

    def test_proji_scheme_passes(self):
        app = self.good()
        self.rewrite_plist(app, {"CFBundleURLTypes": [{"CFBundleURLName": GOOD_ID, "CFBundleURLSchemes": ["proji"]}]})
        code, _out, err = run_checker(app)
        self.assertEqual(code, 0, err)

    def test_missing_icon(self):
        app = self.good()
        os.remove(os.path.join(app, "Contents", "Resources", "proji.icns"))
        self.check_fails(app, "Resources", "icon")

    def test_update_source(self):
        app = self.good()
        path = os.path.join(app, "Contents", "Resources", "nsh",
                            "assets", "nsh-updater.json")
        os.makedirs(os.path.dirname(path))
        with open(path, "w") as h:
            h.write("{}")
        self.check_fails(app, "nsh-updater.json", "update source")

    def test_program_symlink(self):
        app = self.good()
        program = os.path.join(app, "Contents", "MacOS", "proji")
        os.remove(program)
        os.symlink("/bin/true", program)
        self.check_fails(app, "proji", "symlink")

    def test_symlink_outside(self):
        app = self.good()
        outside = os.path.join(self.top, "outside.txt")
        with open(outside, "w") as h:
            h.write("x")
        os.symlink(outside, os.path.join(app, "Contents", "evil"))
        self.check_fails(app, "evil", "outside the bundle")

    def test_credentials_name(self):
        app = self.good()
        path = os.path.join(app, "Contents", "Resources", "credentials.json")
        with open(path, "w") as h:
            h.write("{}")
        self.check_fails(app, "credentials.json", "forbidden")

    def test_sqlite_name(self):
        app = self.good()
        path = os.path.join(app, "Contents", "Resources", "data.sqlite-wal")
        with open(path, "wb") as h:
            h.write(b"x")
        self.check_fails(app, "data.sqlite-wal", "sqlite")

    def test_mock_name(self):
        app = self.good()
        path = os.path.join(app, "Contents", "Resources", "mock-data.json")
        with open(path, "w") as h:
            h.write("{}")
        self.check_fails(app, "mock-data.json", "mock")

    def test_token_word(self):
        app = self.good()
        secret = "JIRA_TOKEN=hunter2-value"
        path = os.path.join(app, "Contents", "Resources", "nsh", "notes.txt")
        with open(path, "w") as h:
            h.write(secret)
        _, err = self.check_fails(app, "notes.txt", "JIRA_TOKEN")
        self.assertNotIn("hunter2-value", err)

    def test_fake_token(self):
        app = self.good()
        secret = "FAKE-proji-test-token-9f2c"
        path = os.path.join(app, "Contents", "Resources", "nsh", "notes.txt")
        with open(path, "w") as h:
            h.write(secret)
        _, err = self.check_fails(app, "notes.txt", "fake test token")
        self.assertNotIn(secret, err)

    def test_user_path_in_text(self):
        app = self.good()
        path = os.path.join(app, "Contents", "Resources", "nsh", "notes.txt")
        with open(path, "w") as h:
            h.write("built at /Users/dev/x")
        self.check_fails(app, "notes.txt", "/Users/")

    def test_user_path_in_binary_is_note(self):
        app = self.good()
        path = os.path.join(app, "Contents", "MacOS", "proji")
        with open(path, "ab") as h:
            h.write(b"\x00/Users/dev/build\x00")
        code, out, err = run_checker(app)
        self.assertEqual(code, 0, f"stdout={out!r} stderr={err!r}")
        self.assertIn("1 binary file(s)", out)

    def test_email_in_js(self):
        app = self.good()
        path = os.path.join(app, "Contents", "Resources", "main.js")
        with open(path, "w") as h:
            h.write(f"// contact {REAL_MAIL}\n")
        _, err = self.check_fails(app, "main.js", "email")
        self.assertNotIn(REAL_MAIL, err)

    def test_example_address_passes(self):
        app = self.good()
        path = os.path.join(app, "Contents", "Resources", "main.js")
        with open(path, "w") as h:
            h.write(f"// contact {GOOD_MAIL}\n")
        code, out, err = run_checker(app)
        self.assertEqual(code, 0, f"stdout={out!r} stderr={err!r}")

    def test_usage_error(self):
        code, _, _ = run_main()
        self.assertEqual(code, 2)

    # Helpers that edit one part of an otherwise good bundle.

    def rewrite_plist(self, app, patch):
        path = os.path.join(app, "Contents", "Info.plist")
        with open(path, "rb") as h:
            plist = plistlib.load(h)
        plist.update(patch)
        plist.setdefault("CFBundleIdentifier", GOOD_ID)
        plist.setdefault("CFBundleExecutable", "proji")
        plist.setdefault("CFBundleIconFile", "proji.icns")
        with open(path, "wb") as h:
            plistlib.dump(plist, h)

    def patch_app_json(self, app, patch):
        path = os.path.join(app, "Contents", "Resources", "nsh", "app.json")
        with open(path, encoding="utf-8") as h:
            info = json.load(h)
        info.update(patch)
        with open(path, "w", encoding="utf-8") as h:
            json.dump(info, h)


if __name__ == "__main__":
    unittest.main()
