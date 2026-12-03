import os
import pathlib
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[2]
with (ROOT / "Cargo.toml").open("rb") as stream:
    workspace_version = tomllib.load(stream)["workspace"]["package"]["version"]
VERSION = os.environ.get("DSEAMS_RELEASE_VERSION", workspace_version)
