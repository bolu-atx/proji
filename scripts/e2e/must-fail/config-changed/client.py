import os, sys
# A run that rewrites its input config.toml. The runner must notice.
path = os.path.join(os.environ["PROJI_CONFIG_DIR"], "config.toml")
open(path, "a").write("# changed\n")
