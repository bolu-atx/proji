import pathlib
import runpy

here = pathlib.Path(__file__).resolve().parents[1]
runpy.run_path(str(here / "sync_driver.py"), run_name="__main__")
