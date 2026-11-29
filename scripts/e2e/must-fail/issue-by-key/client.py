import sys, urllib.request, urllib.error
base = sys.argv[1]
# An issue is read by its numeric ID only. A key is not a route of the mock.
req = urllib.request.Request(base + "/rest/api/3/issue/APP-1?fields=summary", headers={"Authorization": "Basic d3Jvbmc6d3Jvbmc="})
try:
    urllib.request.urlopen(req, timeout=5).read()
except urllib.error.HTTPError:
    pass
