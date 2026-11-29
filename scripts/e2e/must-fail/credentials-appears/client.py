import os
# A run that makes a credentials.json (here with a fake, harmless value). The runner must fail
# the scenario: a run that sets JIRA_API_BASE never reads that file, so it must not exist.
path = os.path.join(os.environ["PROJI_CONFIG_DIR"], "credentials.json")
open(path, "w").write("{}\n")
