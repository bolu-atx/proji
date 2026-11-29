# A search with a JQL that a full sync never sends (it sorts by `updated`). The mock must treat it as
# an UNKNOWN request, not answer it from the project alone.
import base64, json, os, sys, urllib.request, urllib.error
base = sys.argv[1]
auth = base64.b64encode(("e2e@example.test:" + os.environ["JIRA_API_TOKEN"]).encode()).decode()
body = json.dumps({"jql": 'project = "APP" ORDER BY updated DESC', "fields": ["summary"], "maxResults": 100})
req = urllib.request.Request(base + "/rest/api/3/search/jql", data=body.encode(), method="POST",
                             headers={"Authorization": "Basic " + auth, "Content-Type": "application/json"})
try:
    urllib.request.urlopen(req, timeout=5).read()
except urllib.error.HTTPError:
    pass
