import sys, urllib.request, urllib.error
base = sys.argv[1]
# The issue route has one query name, `fields`. `expand` is unknown.
req = urllib.request.Request(base + "/rest/api/3/issue/101?fields=summary&expand=renderedFields", headers={"Authorization": "Basic d3Jvbmc6d3Jvbmc="})
try:
    urllib.request.urlopen(req, timeout=5).read()
except urllib.error.HTTPError:
    pass
