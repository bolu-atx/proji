import sys
from http.client import HTTPConnection
from urllib.parse import urlsplit

# The deprecated /rest/agile/1.0/ issue list of a board. The app uses /rest/software/1.0/ only,
# so this path is not a route of the mock: it logs an unknown request and the runner fails the
# scenario. The token is wrong on purpose: an unknown request is logged before the sign-in check.
parts = urlsplit(sys.argv[1])
if parts.hostname is None or parts.port is None:
    raise SystemExit("the mock server's address has no host and port")
connection = HTTPConnection(parts.hostname, parts.port, timeout=5)
try:
    connection.request(
        "GET",
        "/rest/agile/1.0/board/11/issue?fields=summary&maxResults=100",
        headers={"Authorization": "Basic d3Jvbmc6d3Jvbmc="},
    )
    connection.getresponse().read()
finally:
    connection.close()
