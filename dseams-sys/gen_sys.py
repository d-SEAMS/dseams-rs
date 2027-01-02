#!/usr/bin/env python3
# Copyright (c) d-SEAMS developers
# SPDX-License-Identifier: MIT
"""Write seams-sys/src/lib.rs from include/seams.h.

LuaJIT is not involved. The Rust cdef is the C declarations with the
export macro and the comments removed. Run it again when seams.h grows:

    python3 dseams-sys/gen_sys.py path/to/seams-core/include/seams.h dseams-sys/src/lib.rs
"""

import pathlib
import re
import shutil
import subprocess
import sys

RUST_KEYWORDS = {
    "type",
    "box",
    "ref",
    "move",
    "async",
    "await",
    "dyn",
    "impl",
    "fn",
    "mod",
    "pub",
    "use",
    "self",
    "super",
    "crate",
    "where",
    "as",
    "if",
    "else",
    "for",
    "in",
    "loop",
    "while",
    "return",
    "match",
    "const",
    "static",
    "mut",
    "let",
    "trait",
    "struct",
    "enum",
    "union",
    "extern",
    "unsafe",
}


def rust_name(name):
    if name in RUST_KEYWORDS:
        return f"r#{name}"
    return name


_POINTER_QUAL = {"const", "restrict", "__restrict", "__restrict__"}


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.DOTALL)
    text = re.sub(r"//.*?$", "", text, flags=re.MULTILINE)
    return text


def body_of(text):
    start = text.find("typedef enum seams_status")
    if start < 0:
        raise SystemExit("seams.h has no declaration span the generator knows")
    end = len(text)
    for marker in (
        "#ifdef __cplusplus",
        "#if defined(__cplusplus)",
        "#if defined __cplusplus",
    ):
        at = text.rfind(marker)
        if start < at < end:
            end = at
    if end <= start:
        raise SystemExit("seams.h has no declaration span the generator knows")
    return text[start:end]


def _words_without_qualifiers(ctype):
    return [word for word in ctype.split() if word not in _POINTER_QUAL]


def rust_base(ctype):
    # ``const`` is a word. Replacing the substring turns seams_constraint
    # into a truncated name and then a const pointer.
    ctype = " ".join(_words_without_qualifiers(ctype))
    if ctype in ("int", "seams_status"):
        return "c_int"
    if ctype == "double":
        return "f64"
    if ctype == "size_t":
        return "usize"
    if ctype == "uint32_t":
        return "u32"
    if ctype == "char":
        return "c_char"
    if ctype == "void":
        return "c_void"
    if re.fullmatch(r"seams_[A-Za-z0-9_]+", ctype):
        return ctype
    raise SystemExit(f"unknown C type: {ctype}")


def _legacy_rust_type(text):
    """Pointer shapes this header actually uses.

    ``const`` on the base with one star is ``*const``. Two stars put that
    const on the inner pointer and leave the outer pointer mutable, which is
    ``const int **``. A qualifier written after a star, an array, or a third
    star goes through :func:`_general_rust_type`.
    """
    stars = text.count("*")
    base_src = text.replace("*", " ")
    const = "const" in base_src.split()
    base = rust_base(base_src)
    if stars == 0:
        return base
    if stars == 1:
        return f"*const {base}" if const else f"*mut {base}"
    if stars == 2:
        inner = f"*const {base}" if const else f"*mut {base}"
        return f"*mut {inner}"
    raise SystemExit(f"too many stars: {text}")


def _general_rust_type(text):
    """Arrays stay arrays. ``const`` after a star belongs to that pointer.

    A trailing star is the outermost pointer. Brackets on what remains are
    that pointer's pointee: ``int [4] *`` is ``*mut [c_int; 4]``, and
    ``int * [4]`` is ``[*mut c_int; 4]``. The leftmost bracket is the outer
    array. Top-level pointer const does not change the Rust type.
    """
    stars = []
    star = re.compile(
        r"(.*)\*(?:\s*((?:const|restrict|__restrict|__restrict__)"
        r"(?:\s+(?:const|restrict|__restrict|__restrict__))*))?\s*$"
    )
    while True:
        match = star.fullmatch(text)
        if not match:
            break
        qualifiers = (match.group(2) or "").split()
        if any(word not in _POINTER_QUAL for word in qualifiers):
            raise SystemExit(f"unsupported pointer qualifier: {text}")
        stars.append("const" in qualifiers)
        text = match.group(1).strip()
    dims = []
    brackets = re.fullmatch(r"(.*?)((?:\[\d+\])+)\s*$", text)
    if brackets:
        text = brackets.group(1).strip()
        dims = [int(dim) for dim in re.findall(r"\d+", brackets.group(2))]
        if "[" in text or "*" in text:
            # stars were peeled outside these brackets and still belong there.
            return _compose(_general_rust_type(text), dims, stars)
    if "[" in text or "*" in text:
        raise SystemExit(f"unsupported type: {text}")
    return _compose(rust_base(text), dims, stars, "const" in text.split())


def _compose(rust, dims, stars, base_const=False):
    # dims are outer-first. stars were peeled outer-first.
    for dim in reversed(dims):
        rust = f"[{rust}; {dim}]"
    const_pointee = base_const
    for star_const in reversed(stars):
        rust = ("*const {}" if const_pointee else "*mut {}").format(rust)
        const_pointee = star_const
    return rust


def rust_type(raw):
    text = " ".join(raw.split())
    if text in ("void", ""):
        return None
    pointer_qual = re.search(
        r"\*\s*(?:const|restrict|__restrict|__restrict__)\b", text
    )
    if "[" not in text and not pointer_qual and text.count("*") <= 2:
        return _legacy_rust_type(text)
    return _general_rust_type(text)


def _split_args(args):
    parts = []
    depth = 0
    current = []
    for ch in args:
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append("".join(current).strip())
            current = []
        else:
            current.append(ch)
    tail = "".join(current).strip()
    if tail:
        parts.append(tail)
    return parts


def _declarator(part, decay_array):
    """Return ``(name, C type text, shared base)`` for one declarator.

    A parameter array decays once: ``int a[3][4]`` is a pointer to
    ``int[4]``. A field keeps every dimension. ``int a[2], b`` shares the
    base type ``int`` with ``b``; the array is not part of that base.
    """
    if "(" in part or ")" in part:
        raise SystemExit(f"unsupported declarator: {part}")
    if "[" in part:
        found = re.search(r"(\w+)\s*\[", part)
        if not found:
            raise SystemExit(f"missing declarator name: {part}")
        name = found.group(1)
        prefix = part[: found.start(1)].strip()
        bounds = re.findall(r"\[([^\[\]]*)\]", part[found.start(1) :])
        if not bounds or part[found.start(1) :].count("[") != len(bounds):
            raise SystemExit(f"unsupported array bound: {part}")
        dims = []
        for bound in bounds:
            bound = bound.strip()
            static_bound = re.fullmatch(r"static\s+(\d+)", bound)
            if static_bound:
                dims.append(int(static_bound.group(1)))
            elif bound.isdigit():
                dims.append(int(bound))
            elif bound == "":
                # ``int a[]`` decays to a pointer. A field cannot be unsized here.
                dims.append(None)
            else:
                raise SystemExit(f"unsupported array bound: {part}")
        if decay_array:
            if any(dim is None for dim in dims[1:]):
                raise SystemExit(f"unsupported array bound: {part}")
            inner = "".join(f"[{dim}]" for dim in dims[1:])
            if inner:
                ctype = f"{prefix} {inner} *".strip()
            else:
                ctype = prefix + " *"
            base = prefix
        else:
            if any(dim is None for dim in dims):
                raise SystemExit(f"unsupported array bound: {part}")
            brackets = "".join(f"[{dim}]" for dim in dims)
            ctype = f"{prefix} {brackets}".strip()
            base = prefix
        return name, ctype, base
    if "*" in part:
        tail = part.split("*")[-1].strip().split()
        if not tail:
            raise SystemExit(f"missing declarator name: {part}")
        name = tail[-1]
        extra = [word for word in tail[:-1] if word in _POINTER_QUAL]
        if len(extra) != len(tail) - 1:
            raise SystemExit(f"unsupported declarator: {part}")
        ctype = part[: part.rfind("*") + 1].strip()
        if extra:
            ctype = ctype + " " + " ".join(extra)
        # ``int *a, b`` shares ``int`` with the next bare name.
        base = part[: part.find("*")].strip()
        return name, ctype, base
    words = part.split()
    if not words:
        raise SystemExit(f"missing declarator: {part}")
    name = words[-1]
    ctype = part[: part.rfind(name)].strip()
    return name, ctype, ctype


def split_params(args, decay_array=True):
    args = args.strip()
    if args == "" or args == "void":
        return []
    parsed = []
    shared_base = None
    for part in _split_args(args):
        if part == "...":
            parsed.append(("_", "..."))
            continue
        name, ctype, base = _declarator(part, decay_array)
        # ``int *a, *b`` and ``int *a, b`` both share ``int``. The star stays
        # on ``b``; only a declarator with no type specifier borrows the base.
        if shared_base and not [
            word for word in base.split() if word not in _POINTER_QUAL
        ]:
            ctype = f"{shared_base} {ctype}".strip()
            base = shared_base
        rust = rust_type(ctype)
        if rust is None:
            if part == "void" and not parsed:
                return []
            continue
        parsed.append((name, rust))
        if base:
            shared_base = base
    return parsed


def _c_int(raw):
    """One enumerator. A plain integer uses ``int(text, 0)``.

    A trailing ``u`` or ``l`` suffix is stripped. Literal expressions such
    as ``1<<2`` are accepted. The result has to fit in ``c_int``.
    """
    text = raw.strip()
    plain = re.sub(r"(?<=[0-9A-Fa-fxX])[uUlL]+$", "", text)
    try:
        value = int(plain, 0)
    except ValueError:
        value = _c_int_expr(plain)
    if type(value) is not int or value < -2147483648 or value > 2147483647:
        raise SystemExit(f"enumerator does not fit c_int: {text}")
    return value


def _c_int_expr(text):
    tokens = re.findall(
        r"0[xX][0-9A-Fa-f]+[uUlL]*|\d+[uUlL]*|[A-Za-z_]\w*|<<|>>|[+\-*/%&|^~()]",
        text,
    )
    if "".join(tokens) != re.sub(r"\s+", "", text):
        raise SystemExit(f"unsupported enum value: {text}")
    expression = []
    for token in tokens:
        if re.match(r"[A-Za-z_]", token):
            raise SystemExit(f"unsupported enum value: {text}")
        if token[:1].isdigit():
            expression.append(re.sub(r"[uUlL]+$", "", token))
        else:
            expression.append(token)
    try:
        value = eval(" ".join(expression), {"__builtins__": {}}, {})
    except (
        ArithmeticError,
        MemoryError,
        NameError,
        SyntaxError,
        TypeError,
        ValueError,
    ):
        raise SystemExit(f"unsupported enum value: {text}") from None
    return value


def enums_of(text):
    found = []
    for match in re.finditer(r"\benum\s*(?:\w+\s*)?\{([^{}]*)\}\s*\w*\s*;", text):
        body = match.group(1)
        value = None
        for item in body.split(","):
            item = item.strip()
            if not item:
                continue
            if "=" in item:
                name, raw = item.split("=", 1)
                value = _c_int(raw)
                name = name.strip()
            else:
                name = item.split()[0]
                value = 0 if value is None else value + 1
            found.append((name, value))
    return found


def structs_of(text):
    return re.findall(r"typedef\s+struct\s+(\w+)\s+\1\s*;", text)


def records_of(text):
    # The typedef name is what C callers write. A tag that differs is an alias.
    pattern = r"typedef\s+struct\s+(\w+)\s*\{([^{}]*)\}\s*(\w+)\s*;"
    for tag, fields, name in re.findall(pattern, text):
        declarations = [field.strip() for field in fields.split(";") if field.strip()]
        yield tag, name, split_params(", ".join(declarations), decay_array=False)


def callbacks_of(text):
    pattern = r"typedef\s+(.+?)\s*\(\s*\*\s*(\w+)\s*\)\s*\(([^()]*)\)\s*;"
    for ret, name, args in re.findall(pattern, text):
        yield rust_type(" ".join(ret.split())), name, split_params(args)


def functions_of(text):
    found = []
    # Column 0 only. A `#define SEAMS_API ...(` line must not swallow the
    # following declarations up to the next `);`.
    pattern = r"^SEAMS_API\s+(.*?)\s*(\w+)\s*\((.*?)\)\s*;"
    for match in re.finditer(pattern, text, re.DOTALL | re.MULTILINE):
        pre = text[text.rfind("\n", 0, match.start()) + 1 : match.start()]
        if pre.lstrip().startswith("#"):
            continue
        ret = " ".join(match.group(1).split())
        if "(" in ret:
            raise SystemExit(f"unsupported function declarator: {ret}")
        name = match.group(2)
        args = " ".join(match.group(3).split())
        found.append((rust_type(ret), name, split_params(args)))
    return found


def declaration(ret, name, params):
    """One extern declaration; ``ret`` is None for a C function returning void.

    Clippy of the 1.85 MSRV toolchain rejects ``-> ()`` (clippy::unused_unit).

    >>> declaration(None, "seams_system_destroy", [("sys", "*mut seams_system")])
    ['    pub fn seams_system_destroy(', '        sys: *mut seams_system,', '    );']
    >>> declaration("c_int", "seams_abi", [])
    ['    pub fn seams_abi() -> c_int;']
    """
    name = rust_name(name)
    arrow = "" if ret is None else f" -> {ret}"
    if not params:
        return [f"    pub fn {name}(){arrow};"]
    lines = [f"    pub fn {name}("]
    for pname, ptype in params:
        if ptype == "...":
            lines.append("        ...,")
            continue
        lines.append(f"        {rust_name(pname)}: {ptype},")
    lines.append(f"    ){arrow};")
    return lines


def render(header):
    text = body_of(strip_comments(header))
    lines = [
        "/* Copyright (c) d-SEAMS developers */",
        "/* Generated from include/seams.h by gen_sys.py. Do not edit. */",
        "#![allow(non_camel_case_types, non_snake_case)]",
        "",
        "use std::os::raw::{c_char, c_int, c_void};",
        "",
        "// Keep the Rust libraries whose C entry points the bundled engine calls.",
        "#[cfg(seams_bundled)]",
        "use linkcell as _;",
        "#[cfg(seams_bundled)]",
        "use rgsafemath as _;",
        "",
    ]
    for name, value in enums_of(text):
        lines.append(f"pub const {rust_name(name)}: c_int = {value};")
    lines.append("")
    for name in structs_of(text):
        lines.append("#[repr(C)]")
        lines.append(f"pub struct {rust_name(name)} {{")
        lines.append("    _private: [u8; 0],")
        lines.append("}")
    for tag, name, fields in records_of(text):
        lines.append("#[repr(C)]")
        lines.append(f"pub struct {rust_name(name)} {{")
        if not fields:
            lines.append("    _private: [u8; 0],")
        for field, rust in fields:
            lines.append(f"    pub {rust_name(field)}: {rust},")
        lines.append("}")
        if tag != name:
            lines.append(f"pub type {rust_name(tag)} = {rust_name(name)};")
    for ret, name, args in callbacks_of(text):
        arrow = "" if ret is None else f" -> {ret}"
        lines.append(f'pub type {rust_name(name)} = Option<unsafe extern "C" fn(')
        for arg, rust in args:
            if rust == "...":
                lines.append("    ...,")
            else:
                lines.append(f"    {rust_name(arg)}: {rust},")
        lines.append(f"){arrow}>;")
    lines.append("")
    lines.append('unsafe extern "C" {')
    for ret, name, params in functions_of(text):
        lines.extend(declaration(ret, name, params))
    lines.append("}")
    lines.append("")
    return "\n".join(lines)


def main(argv):
    if len(argv) != 3:
        raise SystemExit("usage: gen_sys.py <seams.h> <lib.rs>")
    header = pathlib.Path(argv[1]).read_text(encoding="utf-8")
    out = pathlib.Path(argv[2])
    out.write_text(render(header), encoding="utf-8")
    rustfmt = shutil.which("rustfmt")
    if rustfmt:
        subprocess.check_call([rustfmt, "--edition", "2021", str(out)])
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
