"""Write a demo fixture: jira-full.json plus a DEMO project of ~1000 issues with epics and blocker chains.

Usage: python3 -I scripts/e2e/make-demo-fixture.py scripts/e2e/fixtures/jira-full.json scripts/e2e/fixtures/jira-demo.json [issues] [epics] [seed]
Made-up data only. Deterministic for a seed.
"""
import copy
import json
import random
import sys

src, out = sys.argv[1], sys.argv[2]
total = int(sys.argv[3]) if len(sys.argv) > 3 else 1000
epics = int(sys.argv[4]) if len(sys.argv) > 4 else 16
rng = random.Random(int(sys.argv[5]) if len(sys.argv) > 5 else 7)

data = json.load(open(src))
proj = copy.deepcopy(data["projects"]["OPS"])
for part in proj.values():
    part.update({"id": "10099", "key": "DEMO", "name": "Demo Roadmap"})
data["projects"]["DEMO"] = proj
data["local_jira"]["projects"].append("DEMO")

STATUS = {
    "new": {"id": "1", "name": "To Do", "statusCategory": {"key": "new"}},
    "indeterminate": {"id": "3", "name": "In Progress", "statusCategory": {"key": "indeterminate"}},
    "done": {"id": "5", "name": "Done", "statusCategory": {"key": "done"}},
}
EPIC = {"id": "10000", "name": "Epic", "hierarchyLevel": 1, "subtask": False}
STORY = {"id": "10001", "name": "Story", "hierarchyLevel": 0, "subtask": False}
PEOPLE = [None] + [
    {"accountId": f"acc-demo-{n:02d}", "displayName": name}
    for n, name in enumerate(["Ada Lovelace", "Grace Hopper", "Alan Turing", "Katherine Johnson", "Linus Pauling"])
]
THEMES = ["Billing", "Search", "Onboarding", "Mobile app", "Reports", "Permissions", "Notifications", "Import",
          "Export", "Audit log", "Dark mode", "Offline", "Payments", "Sharing", "Admin console", "API v2",
          "Performance", "Accessibility", "Localization", "Integrations"]
VERBS = ["Design", "Build", "Test", "Document", "Migrate", "Refactor", "Ship", "Measure", "Review", "Fix"]

first_id, issues, links = 900000, [], []


def issue(n, summary, kind, cat, parent=None, labels=()):
    i = {
        "id": str(first_id + n),
        "key": f"DEMO-{n + 1}",
        "project": "DEMO",
        "fields": {
            "summary": summary,
            "status": STATUS[cat],
            "issuetype": kind,
            "labels": list(labels),
            "assignee": rng.choice(PEOPLE),
            "created": f"@now-{(total - n) * 60}m",
            "updated": f"@now-{rng.randint(1, 30)}d",
        },
    }
    if cat == "done":
        i["changed"] = f"@now-{rng.randint(1, 60)}d"
    if parent is not None:
        i["parent"] = parent
    issues.append(i)
    return i["id"]


def link(n, frm, to):
    links.append({"id": str(990000 + n), "type": {"id": "10200", "name": "Blocks", "inward": "is blocked by",
                  "outward": "blocks"}, "from": frm, "to": to})


epic_ids = [issue(e, f"{THEMES[e % len(THEMES)]}", EPIC, rng.choice(["new", "indeterminate"]),
                  labels=[THEMES[e % len(THEMES)].lower().replace(" ", "-")]) for e in range(epics)]
stories = {e: [] for e in range(epics)}
for n in range(epics, total):
    e = rng.randrange(epics)
    if rng.random() < 0.08:  # some issues have no epic
        e = None
    cat = rng.choices(["new", "indeterminate", "done"], [5, 3, 2])[0]
    theme = THEMES[e % len(THEMES)] if e is not None else "Misc"
    sid = issue(n, f"{rng.choice(VERBS)} {theme.lower()} part {n}", STORY, cat,
                parent=epic_ids[e] if e is not None else None)
    if e is not None:
        stories[e].append(sid)

# Blockers: chains inside each epic, fan-in/fan-out hubs, and links across epics.
count = 0
for e, ids in stories.items():
    rng.shuffle(ids)
    for chain in range(rng.randint(2, 4)):  # chains of 3-7
        length = rng.randint(3, 7)
        start = rng.randrange(max(1, len(ids) - length))
        seq = ids[start:start + length]
        for a, b in zip(seq, seq[1:]):
            link(count, a, b); count += 1
    hub = ids[0]  # one bottleneck that blocks several issues
    for other in rng.sample(ids[1:], min(5, len(ids) - 1)):
        link(count, hub, other); count += 1
all_stories = [i for ids in stories.values() for i in ids]
for _ in range(total // 20):  # cross-epic blockers
    a, b = rng.sample(all_stories, 2)
    link(count, a, b); count += 1

data["issues"] += issues
data["links"] += links
data["note"] = data["note"] + f" DEMO: {len(issues)} generated issues, {epics} epics, {len(links)} blocker links."
json.dump(data, open(out, "w"), indent=1)
print(f"wrote {out}: DEMO {len(issues)} issues, {epics} epics, {len(links)} blocker links")
