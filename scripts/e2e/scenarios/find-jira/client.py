import pathlib
import runpy

here = pathlib.Path(__file__).resolve().parent
runpy.run_path(str(here.parents[1] / "sync_driver.py"), init_globals={"SCENARIO": str(here)}, run_name="__main__")
