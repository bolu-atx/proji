import sys, urllib.request, urllib.error
base = sys.argv[1]
# The comment route has the names startAt, maxResults and orderBy. `expand` is unknown, and a name may not repeat.
req = urllib.request.Request(base + "/rest/api/3/issue/101/comment?startAt=0&startAt=1&expand=renderedBody", headers={"Authorization": "Basic d3Jvbmc6d3Jvbmc="})
try:
    urllib.request.urlopen(req, timeout=5).read()
except urllib.error.HTTPError:
    pass
