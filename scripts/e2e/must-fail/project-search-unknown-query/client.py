import sys, urllib.request, urllib.error
base = sys.argv[1]
req = urllib.request.Request(base + "/rest/api/3/project/search?query=SECRETVALUE&startAt=0", headers={"Authorization": "Basic d3Jvbmc6d3Jvbmc="})
try:
    urllib.request.urlopen(req, timeout=5).read()
except urllib.error.HTTPError:
    pass
