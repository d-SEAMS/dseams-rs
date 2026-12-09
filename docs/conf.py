# Copyright (c) d-SEAMS developers
"""Sphinx configuration for the dseams Rust documentation (Org-mode -> RST -> Shibuya)."""

from __future__ import annotations

import os
import tomllib
from pathlib import Path

ROOT = Path(os.environ.get("DSEAMS_RS_ROOT", Path(__file__).resolve().parents[1]))
_cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))

project = "dseams"
author = "Rohit Goswami, Ruhila Goswami"
copyright = "d-SEAMS developers"
version = _cargo["workspace"]["package"]["version"]
release = version

extensions = [
    "sphinx_copybutton",
    "sphinx.ext.mathjax",
]
source_suffix = {
    ".rst": "restructuredtext",
}
exclude_patterns = ["_build", "book", "orgmode", "contributing"]
root_doc = "index"

html_theme = "shibuya"
html_title = "dseams Rust Documentation"
html_baseurl = "https://rust.dseams.info/"
html_static_path = ["_static"]
html_favicon = "_static/dseams/favicon.ico"
html_css_files = [
    "dseams/dseams-tokens.css",
    "dseams/dseams-family.css",
    "dseams/dseams-shibuya.css",
]
html_theme_options = {
    "github_url": "https://github.com/d-SEAMS/dseams-rs",
    "accent_color": "blue",
    "dark_code": True,
    "show_ai_links": False,
    "globaltoc_expand_depth": 1,
    "toctree_collapse": True,
    "toctree_maxdepth": 3,
    "toctree_titles_only": True,
    "nav_links": [
        {"title": "Getting started", "url": "getting-started"},
        {"title": "User guide", "url": "user-guide/index"},
        {"title": "API reference", "url": "api"},
        {"title": "Building from source", "url": "development"},
    ],
}
html_sidebars = {
    "**": [
        "sidebars/localtoc.html",
    ],
}
templates_path = ["_templates"]
html_show_sourcelink = False
