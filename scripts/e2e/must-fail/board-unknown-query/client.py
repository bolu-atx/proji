import sys
from http.client import HTTPConnection
from urllib.parse import urlsplit

# The board list takes projectKeyOrId, startAt and maxResults, each once. `type` is unknown, so
# the mock logs an unknown request and the runner fails the scenario. The token is wrong on
# purpose: an unknown request is logged before the sign-in check.
parts = urlsplit(sys.argv[1])
if parts.hostname is None or parts.port is None:
    raise SystemExit("the mock server's address has no host and port")
connection = HTTPConnection(parts.hostname, parts.port, timeout=5)
try:
    connection.request(
        "GET",
        "/rest/agile/1.0/board?projectKeyOrId=APP&startAt=0&maxResults=50&type=scrum",
        headers={"Authorization": "Basic d3Jvbmc6d3Jvbmc="},
    )
    connection.getresponse().read()
finally:
    connection.close()
