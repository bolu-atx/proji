// Which addresses a link may open. NONE OF THESE TESTS HAS BEEN RUN.
import { expect, test } from "nsh/test";

import { safeUrl } from "./safe-link";

test("absolute http and https addresses with a host are allowed, as they are", () => {
  for (const url of ["https://example.test", "http://example.test/", "https://example.test/a/b?c=d#e", "HTTPS://EXAMPLE.TEST/x", "https://example.test:8443/x", "https://[::1]/x"]) {
    expect(safeUrl(url)).toBe(url);
  }
});

test("every other scheme, a missing host, a user name, a backslash, a space and a control character are refused", () => {
  const bad = [
    "",
    "javascript:alert(1)",
    "JaVaScRiPt:alert(1)",
    "file:///etc/passwd",
    "mailto:a@b.test",
    "data:text/html,x",
    "ftp://example.test/",
    "//example.test/x",
    "/relative/path",
    "#anchor",
    "example.test",
    "https://",
    "https:///path",
    "https://trusted@evil.test/",
    "https://user:pass@example.test/",
    "https://example.test/a b",
    "https://example.test/a\\b",
    "https://example.test/\nx",
    "https://example.test/\u0000x",
    " https://example.test/",
    "https://example.test/" + "a".repeat(5000),
  ];
  for (const url of bad) expect(safeUrl(url)).toBeNull();
});
