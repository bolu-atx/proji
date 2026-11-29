import sys, urllib.request, urllib.error
base = sys.argv[1]
# `orderBy` is not a name of this route: the mock must log an unknown request and the runner must fail.
req = urllib.request.Request(base + "/rest/api/3/priority/search?startAt=0&maxResults=10&orderBy=SECRETVALUE", headers={"Authorization": "Basic d3Jvbmc6d3Jvbmc="})
try:
    urllib.request.urlopen(req, timeout=5).read()
except urllib.error.HTTPError:
    pass
