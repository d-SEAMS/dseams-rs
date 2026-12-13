#!/usr/bin/env python3
# Copyright (c) d-SEAMS developers
"""Build dseams-rs Org-mode documentation into Sphinx Shibuya HTML."""

from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

DOCS_DIR = Path(__file__).resolve().parent
ROOT_DIR = DOCS_DIR.parent
ORG_DIR = DOCS_DIR / "orgmode"

LINK_RE = re.compile(r"`([^`<]+?)\s*<([^>]+\.(?:org|rst)(?:#[^>]*)?)>`__?")
CODE_LINK_RE = re.compile(r"```([^`<]+?)``\s*<([^>]+)>`__?")
FILE_DIRECTIVE_RE = re.compile(r"^(\s*\.\.\s+(?:figure|image)::\s+)file://(/[^\s]+)", re.M)


def _fix_raw_block_spacing(text: str) -> str:
    """Ensure a blank line terminates indented .. raw:: blocks emitted by pandoc."""
    lines = text.splitlines(keepends=True)
    out: list[str] = []
    in_raw = False
    saw_body = False
    for line in lines:
        if in_raw:
            if line.strip() == "":
                out.append(line)
                continue
            if line.startswith(" "):
                saw_body = True
                out.append(line)
                continue
            if saw_body and out and out[-1].strip() != "":
                out.append("\n")
            in_raw = False
            saw_body = False
        if line.startswith(".. raw::"):
            in_raw = True
            saw_body = False
        out.append(line)
    return "".join(out)


def _book_org_files() -> list[Path]:
    files = []
    for path in sorted(ORG_DIR.rglob("*.org")):
        rel = path.relative_to(ORG_DIR)
        if rel.parts and rel.parts[0] == "contributing":
            continue
        files.append(path)
    return files


def _rewrite_rst_links(rst_path: Path, rel_org: Path) -> None:
    """Convert relative .org/.rst links emitted by ox-rst/pandoc into Sphinx :doc: roles."""
    text = rst_path.read_text(encoding="utf-8")
    current_dir = rel_org.parent

    def repl(match: re.Match[str]) -> str:
        label, target = match.group(1), match.group(2)
        if target.startswith(("http://", "https://", "mailto:", "#")):
            return match.group(0)
        path_part, _, _frag = target.partition("#")
        if not path_part.endswith((".org", ".rst")):
            return match.group(0)
        resolved = os.path.normpath((current_dir / path_part[:-4]).as_posix())
        if resolved.startswith("./"):
            resolved = resolved[2:]
        return f":doc:`{label} </{resolved}>`"

    after_raw = _fix_raw_block_spacing(text)
    after_fig = FILE_DIRECTIVE_RE.sub(r"\1\2", after_raw)
    after_code_links = CODE_LINK_RE.sub(r"`\1 <\2>`__", after_fig)
    after_links = LINK_RE.sub(repl, after_code_links)
    changed_inline = after_links != after_fig
    updated = _realign_grid_tables(after_links) if changed_inline else after_links
    if updated != text:
        rst_path.write_text(updated, encoding="utf-8")


def _realign_grid_tables(text: str) -> str:
    """Re-align simple RST grid tables whose cell widths changed after link rewriting."""
    lines = text.splitlines(keepends=True)
    out: list[str] = []
    i = 0
    while i < len(lines):
        line = lines[i]
        stripped = line.lstrip(" ")
        indent = line[: len(line) - len(stripped)]
        if re.match(r"^\+[-+]+\+\r?\n?$", stripped):
            block: list[str] = []
            j = i
            while j < len(lines):
                s = lines[j]
                if not s.startswith(indent):
                    break
                body = s[len(indent):].rstrip("\r\n")
                if not body or body[0] not in "+|" or body[-1] not in "+|":
                    break
                block.append(body)
                j += 1
            ncols = len(block[0].split("+")) - 2
            ok = ncols > 0 and all(
                (len(b.split("+")) - 2 == ncols if b[0] == "+" else len(b.split("|")) - 2 == ncols)
                for b in block
            )
            if ok:
                widths = [3] * ncols
                for b in block:
                    if b[0] == "|":
                        cells = b.split("|")[1:-1]
                        for c_idx, cell in enumerate(cells):
                            widths[c_idx] = max(widths[c_idx], len(cell.strip()) + 2)
                for b in block:
                    if b[0] == "+":
                        fill = "=" if "=" in b else "-"
                        rebuilt = "+" + "+".join(fill * w for w in widths) + "+"
                    else:
                        cells = b.split("|")[1:-1]
                        rebuilt = "|" + "|".join(
                            f" {c.strip():<{w - 2}} " for c, w in zip(cells, widths)
                        ) + "|"
                    out.append(f"{indent}{rebuilt}\n")
                i = j
                continue
        out.append(line)
        i += 1
    return "".join(out)


def _ensure_rst_title(org_file: Path, rst_file: Path) -> None:
    """Ensure pandoc-converted RST preserves the Org #+TITLE as a top-level heading."""
    title = None
    for line in org_file.read_text(encoding="utf-8").splitlines():
        m = re.match(r"^\s*#\+TITLE:\s*(.+?)\s*$", line, re.IGNORECASE)
        if m:
            title = m.group(1).strip()
            break
    if not title:
        return
    body = rst_file.read_text(encoding="utf-8")
    first_nonempty = [ln for ln in body.splitlines() if ln.strip()][:2]
    if (
        len(first_nonempty) >= 2
        and set(first_nonempty[1]) <= set("=-~^#*+\"'`")
        and len(first_nonempty[1]) >= len(first_nonempty[0])
    ):
        return
    bar = "=" * len(title)
    rst_file.write_text(f"{bar}\n{title}\n{bar}\n\n{body}", encoding="utf-8")


def export_org_to_rst(rst_dir: Path) -> None:
    """Export docs/orgmode/**/*.org (excluding contributing/) to rst_dir."""
    rst_dir.mkdir(parents=True, exist_ok=True)
    org_files = _book_org_files()
    emacs = shutil.which("emacs")
    used_emacs = False
    if emacs:
        env = dict(os.environ)
        env["DSEAMS_ORG_DIR"] = str(ORG_DIR)
        env["DSEAMS_RST_DIR"] = str(rst_dir)
        res = subprocess.run(
            [emacs, "--batch", "-l", str(DOCS_DIR / "export.el")],
            cwd=DOCS_DIR,
            env=env,
            capture_output=True,
            text=True,
        )
        if res.returncode == 0 and any(rst_dir.rglob("*.rst")):
            used_emacs = True
        else:
            sys.stderr.write(
                f"emacs ox-rst unavailable ({res.returncode}); falling back to pandoc\n"
            )

    if not used_emacs:
        pandoc = shutil.which("pandoc")
        if not pandoc:
            raise RuntimeError("Neither Emacs (with ox-rst) nor pandoc is available on PATH")
        for org_file in org_files:
            rel = org_file.relative_to(ORG_DIR)
            out_file = rst_dir / rel.with_suffix(".rst")
            out_file.parent.mkdir(parents=True, exist_ok=True)
            subprocess.run(
                [pandoc, "--from=org", "--to=rst", "--wrap=none", str(org_file), "-o", str(out_file)],
                check=True,
            )
            _ensure_rst_title(org_file, out_file)

    for org_file in org_files:
        rel = org_file.relative_to(ORG_DIR)
        rst_file = rst_dir / rel.with_suffix(".rst")
        if rst_file.is_file():
            _rewrite_rst_links(rst_file, rel)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", "-o", type=Path, default=DOCS_DIR / "book")
    args = parser.parse_args()

    out_dir = args.output.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory(prefix="dseams-rs-docs-") as tmp:
        stage = Path(tmp) / "src"
        export_org_to_rst(stage)
        shutil.copy2(DOCS_DIR / "conf.py", stage / "conf.py")
        shutil.copytree(DOCS_DIR / "_static", stage / "_static", dirs_exist_ok=True)
        shutil.copytree(DOCS_DIR / "_templates", stage / "_templates", dirs_exist_ok=True)

        doctrees = Path(tmp) / "doctrees"
        env = dict(os.environ, DSEAMS_RS_ROOT=str(ROOT_DIR))
        subprocess.run(
            [
                sys.executable,
                "-m",
                "sphinx",
                "-W",
                "-b",
                "html",
                "-d",
                str(doctrees),
                str(stage),
                str(out_dir),
            ],
            env=env,
            check=True,
        )

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
