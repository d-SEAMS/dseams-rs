#!/usr/bin/env python3
# Copyright (c) d-SEAMS developers
# SPDX-License-Identifier: MIT
"""Fill dseams-sys/vendor/ with the pinned seams-core sources and Eigen.

The `bundled` feature compiles libseams from vendor/, and cargo package
ships it. The seams-core tag is the one in seams-core.env at the
repository root. Run this before cargo package or cargo publish:

    python3 dseams-sys/vendor.py                      # download the pinned tag
    python3 dseams-sys/vendor.py --source ../seams-core  # git archive from a checkout

Eigen comes from the 3.4.0 release tarball, checked against its sha256.
Pass --eigen-tarball to use a tarball that is already on disk.
LinkCell headers and the C++ exception implementation come from the crate
pinned in Cargo.lock. Optional SEAMS_CORE_SHA256 pins the GitHub tar.gz.
"""

import argparse
import hashlib
import io
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import urllib.parse
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
PIN_FILE = HERE.parent / "seams-core.env"
EIGEN_VERSION = "3.4.0"
EIGEN_URL = f"https://gitlab.com/libeigen/eigen/-/archive/{EIGEN_VERSION}/eigen-{EIGEN_VERSION}.tar.gz"
EIGEN_SHA256 = "8586084f71f9bde545ee7fa6d00288b264a2b7ac3607b974e54d13e7162c1c72"
# The headers of the commit that seams-core pins. The crates of this version
# carry the same Rust code and no C++ headers.
RGSAFEMATH_VERSION = "0.28.1"
RGSAFEMATH_COMMIT = "926a1abea36df83446d2b162b9cf78dd900c5253"
RGSAFEMATH_SHA256 = "c3c11039203b5d947ccd383041493926d82f231bc2a68d4bff05107e6016f84c"
RGSAFEMATH_HEADERS = (
    "rgsafemath.h",
    "rgsafemath.hpp",
    "rgsafemath_exact.hpp",
    "rgsafemath_geometry.hpp",
    "rgsafemath_lanes.hpp",
    "rgsafemath_lanes_body.hpp",
    "rgsafemath_lanes_each.hpp",
    "rgsafemath_log.hpp",
    "rgsafemath_scalar.hpp",
    "rgsafemath_version.h",
)
# MPL2 for the library, BSD for AlignedBox.h, Apache for BFloat16.h.
EIGEN_NOTICES = ("COPYING.MPL2", "COPYING.BSD", "COPYING.APACHE", "COPYING.README")
MAX_DOWNLOAD = 512 * 1024 * 1024
MAX_UNCOMPRESSED = 1024 * 1024 * 1024
MAX_FILE = 64 * 1024 * 1024
MAX_MEMBERS = 100000
_GIT_DROP = {
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_NAMESPACE",
    "GIT_COMMON_DIR",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
}


def rel_parts(rel):
    if (
        not isinstance(rel, str)
        or not rel
        or "\\" in rel
        or "\x00" in rel
        or any(ord(char) < 32 for char in rel)
    ):
        raise SystemExit(f"refusing path {rel!r}")
    base = pathlib.PurePosixPath(rel)
    parts = tuple(part for part in base.parts if part != ".")
    if base.is_absolute() or not parts or any(part == ".." for part in parts):
        raise SystemExit(f"refusing path {rel!r}")
    return parts


def safe_rel(dest, rel):
    root = dest.resolve()
    target = root.joinpath(*rel_parts(rel))
    if not target.resolve().is_relative_to(root):
        raise SystemExit(f"refusing path {rel!r}")
    return target


def plant(dest, rel, src, size, budget):
    if not 0 <= size <= MAX_FILE or budget[0] + size > MAX_UNCOMPRESSED:
        raise SystemExit(f"{rel} exceeds size limit")
    blob = src.read(size + 1)
    if len(blob) != size:
        raise SystemExit(f"{rel} size mismatch")
    target = safe_rel(dest, rel)
    target.parent.mkdir(parents=True, exist_ok=True)
    # A directory created above can be replaced by a symlink before the write.
    target = safe_rel(dest, rel)
    flags = os.O_CREAT | os.O_EXCL | os.O_WRONLY | getattr(os, "O_NOFOLLOW", 0)
    try:
        fd = os.open(target, flags, 0o644)
    except FileExistsError:
        raise SystemExit(f"duplicate path {rel}") from None
    with os.fdopen(fd, "wb") as out:
        out.write(blob)
    os.chmod(target, 0o644)
    budget[0] += len(blob)


def sha256_file(path):
    digest = hashlib.sha256()
    total = 0
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            total += len(chunk)
            if total > MAX_DOWNLOAD:
                raise SystemExit(f"{path} exceeds download limit")
            digest.update(chunk)
    return digest.hexdigest()


def git_env():
    env = {
        key: value
        for key, value in os.environ.items()
        if key not in _GIT_DROP and not key.startswith("GIT_CONFIG_")
    }
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_COUNT="0")
    return env


def git_argv(checkout, *args):
    return [
        "git",
        "--no-replace-objects",
        "-c",
        "tar.tar.command=cat",
        "-C",
        str(checkout),
        *args,
    ]


def remove_path(path):
    if not path.exists() and not path.is_symlink():
        return
    if path.is_symlink() or path.is_file():
        path.unlink()
    else:
        shutil.rmtree(path)


def swap_in(staging, vendor):
    """Publish staging only after it is complete. A failure keeps the old tree."""
    backup = vendor.with_name(".vendor-prev")
    remove_path(backup)
    moved = vendor.is_symlink() or vendor.exists()
    if moved:
        vendor.rename(backup)
    try:
        staging.rename(vendor)
    except BaseException:
        if moved and not (vendor.is_symlink() or vendor.exists()):
            backup.rename(vendor)
        raise
    remove_path(backup)


def env_value(raw):
    value = raw.strip()
    if value[:1] in "\"'":
        end = value.find(value[0], 1)
        if end < 0:
            raise SystemExit(f"unterminated quote in {PIN_FILE}")
        return value[1:end]
    cut = value.find(" #")
    return value if cut < 0 else value[:cut].rstrip()


def validate_ref(ref):
    if ".." in ref or not re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9._+/-]{0,200}", ref):
        raise SystemExit(f"refusing seams-core ref {ref!r}")
    return ref


def sources():
    listed = []
    path = HERE / "sources.txt"
    try:
        lines = path.read_text().splitlines()
    except OSError as exc:
        raise SystemExit(f"cannot read {path}: {exc}") from None
    for line in lines:
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        rel = line.split(":", 1)[1].strip() if ":" in line else line
        listed.append("/".join(rel_parts(rel)))
    return listed


def pin():
    if not PIN_FILE.is_file():
        raise SystemExit(f"missing {PIN_FILE}")
    values = {}
    for lineno, raw in enumerate(PIN_FILE.read_text().splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("export "):
            line = line[7:].strip()
        if "=" not in line:
            raise SystemExit(f"{PIN_FILE}:{lineno}: expected KEY=VALUE")
        key, value = line.split("=", 1)
        key = key.strip()
        if not key:
            raise SystemExit(f"{PIN_FILE}:{lineno}: empty key")
        values[key] = env_value(value)
    for key in ("SEAMS_CORE_REPO", "SEAMS_CORE_REF"):
        if not values.get(key):
            raise SystemExit(f"{PIN_FILE} missing {key}")
    digest = values.get("SEAMS_CORE_SHA256") or None
    if digest is not None and not re.fullmatch(r"[0-9a-fA-F]{64}", digest):
        raise SystemExit("SEAMS_CORE_SHA256 must be 64 hex characters")
    return values["SEAMS_CORE_REPO"], values["SEAMS_CORE_REF"], digest.lower() if digest else None


def fetch(url, path):
    parsed = urllib.parse.urlparse(url)
    if parsed.scheme != "https" or not parsed.hostname or parsed.username or parsed.password:
        raise SystemExit(f"refusing URL {url}")
    request = urllib.request.Request(url, headers={"User-Agent": "dseams-sys-vendor"})
    with urllib.request.urlopen(request, timeout=60) as response, open(path, "wb") as out:
        final = urllib.parse.urlparse(response.geturl())
        if final.scheme != "https" or final.username:
            raise SystemExit(f"refusing redirect to {response.geturl()}")
        declared = response.headers.get("Content-Length")
        if declared is not None and declared.isdigit() and int(declared) > MAX_DOWNLOAD:
            raise SystemExit(f"{url} exceeds download limit")
        total = 0
        while True:
            chunk = response.read(1 << 20)
            if not chunk:
                break
            total += len(chunk)
            if total > MAX_DOWNLOAD:
                raise SystemExit(f"{url} exceeds download limit")
            out.write(chunk)


def wanted(rel):
    """True for the files the bundled build reads, relative to seams-core."""
    if rel in WANTED:
        return True
    parent, _, name = rel.rpartition("/")
    return parent == "src/include/internal" and name.endswith((".hpp", ".h"))


def archive_members(archive):
    """Read members until the cap. ``getmembers`` would finish a header bomb first."""
    members = []
    for member in archive:
        members.append(member)
        if len(members) > MAX_MEMBERS:
            raise SystemExit(f"archive has more than {MAX_MEMBERS} members")
    return members


def extract_seams(archive, dest, strip):
    members = archive_members(archive)
    count = 0
    budget = [0]
    for member in members:
        if not member.isfile():
            continue
        name_parts = member.name.split("/", strip)
        if len(name_parts) <= strip:
            continue
        rel = name_parts[strip]
        if not wanted(rel):
            continue
        src = archive.extractfile(member)
        if src is None:
            raise SystemExit(f"cannot read {member.name}")
        with src:
            plant(dest, rel, src, member.size, budget)
        count += 1
    missing = [rel for rel in WANTED if not safe_rel(dest, rel).is_file()]
    if missing:
        raise SystemExit(f"seams-core archive lacks {', '.join(missing)}")
    return count


def seams_from_checkout(checkout, ref, dest):
    checkout = pathlib.Path(checkout)
    if not checkout.is_dir():
        raise SystemExit(f"{checkout} is not a directory")
    env = git_env()
    probe = subprocess.run(
        git_argv(checkout, "cat-file", "-e", f"{ref}^{{commit}}"),
        check=False,
        capture_output=True,
        env=env,
    )
    if probe.returncode != 0:
        raise SystemExit(f"{checkout} has no commit {ref}; fetch it first")
    proc = subprocess.run(
        git_argv(checkout, "archive", "--format=tar", "--", ref),
        check=False,
        capture_output=True,
        env=env,
    )
    if proc.returncode != 0:
        err = proc.stderr.decode("utf-8", "replace").strip()
        raise SystemExit(err or "git archive failed")
    if len(proc.stdout) > MAX_UNCOMPRESSED:
        raise SystemExit("git archive exceeds size limit")
    with tarfile.open(fileobj=io.BytesIO(proc.stdout), mode="r:") as archive:
        return extract_seams(archive, dest, 0)


def seams_from_github(repo, ref, dest, tmp, digest):
    parsed = urllib.parse.urlparse(repo.rstrip("/"))
    if parsed.scheme != "https" or not parsed.hostname or parsed.username or parsed.password:
        raise SystemExit("SEAMS_CORE_REPO must be an https URL without userinfo")
    tarball = pathlib.Path(tmp) / "seams-core.tar.gz"
    fetch(f"{repo.rstrip('/')}/archive/{urllib.parse.quote(ref, safe='/+')}.tar.gz", tarball)
    got = sha256_file(tarball)
    if digest is None:
        print(
            "warning: SEAMS_CORE_SHA256 unset; seams-core tarball is not digest-pinned",
            file=sys.stderr,
        )
    elif got != digest:
        raise SystemExit(f"seams-core sha256 {got}, expected {digest}")
    with tarfile.open(tarball) as archive:
        return extract_seams(archive, dest, 1)


def unpack_eigen(tarball, dest):
    tarball = pathlib.Path(tarball)
    if not tarball.is_file():
        raise SystemExit(f"no eigen tarball {tarball}")
    digest = sha256_file(tarball)
    if digest != EIGEN_SHA256:
        raise SystemExit(f"{tarball}: sha256 {digest}, expected {EIGEN_SHA256}")
    prefix = f"eigen-{EIGEN_VERSION}/"
    budget = [0]
    dest.mkdir(parents=True, exist_ok=True)
    with tarfile.open(tarball) as archive:
        for member in archive_members(archive):
            if not member.isfile() or not member.name.startswith(prefix):
                continue
            rel = member.name[len(prefix) :]
            if rel not in EIGEN_NOTICES and not rel.startswith("Eigen/"):
                continue
            src = archive.extractfile(member)
            if src is None:
                raise SystemExit(f"cannot read {member.name}")
            with src:
                plant(dest, rel, src, member.size, budget)
    missing = [name for name in ("Eigen/Core",) + EIGEN_NOTICES if not safe_rel(dest, name).is_file()]
    if missing:
        raise SystemExit(f"eigen archive lacks {', '.join(missing)}")


def vendor_linkcell(dest, tmp):
    """Copy the C and C++ inputs from the exact crate the engine links."""
    lock_path = HERE.parent / "Cargo.lock"
    try:
        packages = tomllib.loads(lock_path.read_text())["package"]
    except (OSError, tomllib.TOMLDecodeError, KeyError) as exc:
        raise SystemExit(f"cannot read {lock_path}: {exc}") from None
    hits = [pkg for pkg in packages if isinstance(pkg, dict) and pkg.get("name") == "linkcell"]
    if len(hits) != 1:
        raise SystemExit(f"Cargo.lock has {len(hits)} linkcell packages; expected 1")
    package = hits[0]
    version = str(package.get("version") or "")
    checksum = str(package.get("checksum") or "").lower()
    source = str(package.get("source") or "")
    if (
        not source.startswith("registry+")
        or not re.fullmatch(r"[0-9a-f]{64}", checksum)
        or not re.fullmatch(r"[A-Za-z0-9._+-]+", version)
    ):
        raise SystemExit("linkcell lock entry is not a checksum-pinned crates.io crate")
    stem = f"linkcell-{version}"
    tarball = pathlib.Path(tmp) / f"{stem}.crate"
    fetch(f"https://static.crates.io/crates/linkcell/{stem}.crate", tarball)
    got = sha256_file(tarball)
    if got != checksum:
        raise SystemExit(f"{tarball}: sha256 {got}, expected {checksum}")
    dest.mkdir()
    budget = [0]
    with tarfile.open(tarball) as archive:
        for path in ("include/linkcell.h", "include/linkcell.hpp", "src/error.cpp"):
            member_name = f"{stem}/{path}"
            try:
                member = archive.getmember(member_name)
            except KeyError:
                raise SystemExit(f"linkcell crate lacks {path}") from None
            if not member.isfile() or member.size <= 0:
                raise SystemExit(f"linkcell crate entry {path} is not a regular file")
            src = archive.extractfile(member)
            if src is None:
                raise SystemExit(f"cannot read {member.name}")
            with src:
                plant(dest, pathlib.PurePosixPath(path).name, src, member.size, budget)


def vendor_rgsafemath(dest, tmp):
    """Take the public headers and licence that belong to the crate Cargo links."""
    packages = tomllib.loads((HERE.parent / "Cargo.lock").read_text())["package"]
    versions = [p["version"] for p in packages if p["name"] == "rgsafemath-capi"]
    if versions != [RGSAFEMATH_VERSION]:
        raise SystemExit("the rgsafemath header pin must match Cargo.lock")
    url = f"https://codeload.github.com/OmniPotentRPC/rgsafemath/tar.gz/{RGSAFEMATH_COMMIT}"
    tarball = pathlib.Path(tmp) / "rgsafemath.tar.gz"
    fetch(url, tarball)
    if sha256_file(tarball) != RGSAFEMATH_SHA256:
        raise SystemExit(f"{tarball}: rgsafemath source checksum mismatch")
    dest.mkdir()
    budget = [0]
    with tarfile.open(tarball) as archive:
        for path in (*(f"include/{name}" for name in RGSAFEMATH_HEADERS), "LICENSE"):
            member = archive.getmember(f"rgsafemath-{RGSAFEMATH_COMMIT}/{path}")
            if not member.isfile() or not 0 < member.size <= MAX_FILE:
                raise SystemExit(f"invalid rgsafemath entry {path}")
            with archive.extractfile(member) as src:
                plant(dest, pathlib.PurePosixPath(path).name, src, member.size, budget)


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--source", help="seams-core git checkout holding the pinned tag")
    parser.add_argument("--eigen-tarball", help=f"eigen-{EIGEN_VERSION}.tar.gz on disk")
    args = parser.parse_args(argv)
    repo, ref, digest = pin()
    ref = validate_ref(ref)
    vendor = HERE / "vendor"
    staging = HERE / ".vendor-staging"
    remove_path(staging)
    staging.mkdir()
    os.chmod(staging, 0o755)
    try:
        with tempfile.TemporaryDirectory() as tmp:
            if args.source:
                count = seams_from_checkout(pathlib.Path(args.source), ref, staging)
            else:
                count = seams_from_github(repo, ref, staging, tmp, digest)
            print(f"seams-core {ref}: {count} files")
            tarball = args.eigen_tarball
            if tarball is None:
                tarball = pathlib.Path(tmp) / f"eigen-{EIGEN_VERSION}.tar.gz"
                fetch(EIGEN_URL, tarball)
            unpack_eigen(tarball, staging / "eigen")
            vendor_linkcell(staging / "linkcell", tmp)
            vendor_rgsafemath(staging / "rgsafemath", tmp)
        if not any(item.is_file() for item in staging.rglob("*")):
            raise SystemExit("refusing to publish an empty vendor tree")
        swap_in(staging, vendor)
    except BaseException:
        remove_path(staging)
        raise
    total = sum(1 for path in vendor.rglob("*") if path.is_file())
    print(f"vendored {total} files into {vendor}")
    return 0


WANTED = sources() + ["include/seams.h", "include/seams_version.h.in", "LICENSE"]

if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
