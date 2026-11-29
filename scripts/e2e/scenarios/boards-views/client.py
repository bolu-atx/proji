import pathlib, runpy
here = pathlib.Path(__file__).resolve().parent
runpy.run_path(str(here.parents[1] / "sync_driver.py"), run_name="__main__")
