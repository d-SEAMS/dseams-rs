#!/usr/bin/env python3
"""Add and validate search and plain-text index metadata on generated documentation pages."""

import argparse
import html
import json
import re
import sys
from pathlib import Path
from urllib.parse import quote
from xml.etree import ElementTree

DESCRIPTION = (
    "Rust documentation for d-SEAMS molecular trajectory analysis, including "
    "ice classification, clathrate cages, and primitive rings."
)
DOI = "https://doi.org/10.1021/acs.jcim.0c00031"
REPOSITORY = "https://github.com/d-SEAMS/dseams-rs"
SITE_NAME = "dseams Rust documentation"
SOCIAL_IMAGE = "https://dseams.info/images/og-card.png"
START = "<!-- dseams-seo:start -->"
END = "<!-- dseams-seo:end -->"
REPO_ROOT = Path(__file__).resolve().parent.parent


def package_version():
    cargo = REPO_ROOT / "Cargo.toml"
    if cargo.is_file():
        match = re.search(
            r'^version\s*=\s*"([^"]+)"',
            cargo.read_text(encoding="utf-8"),
            re.M,
        )
        if match:
            return match.group(1)
    return ""


def canonical_url(base_url, relative):
    path = relative.as_posix()
    if path == "index.html":
        path = ""
    elif path.endswith("/index.html"):
        path = path[: -len("index.html")]
    return base_url.rstrip("/") + "/" + quote(path, safe="/.-~")


def page_title(text, relative):
    match = re.search(r"<title\b[^>]*>(.*?)</title\s*>", text, re.I | re.S)
    if match:
        title = html.unescape(re.sub(r"<[^>]+>", "", match.group(1))).strip()
        if title:
            return re.sub(r"\s+", " ", title)
    label = relative.stem.replace("-", " ").replace("_", " ").strip().title()
    return f"{label or 'Documentation'} - {SITE_NAME}"


def remove_generated_metadata(text):
    text = re.sub(
        re.escape(START) + r".*?" + re.escape(END) + r"\s*",
        "",
        text,
        flags=re.S,
    )
    text = re.sub(
        r"<meta\b(?=[^>]*\bname\s*=\s*['\"]description['\"])[^>]*>\s*",
        "",
        text,
        flags=re.I,
    )
    text = re.sub(
        r"<link\b(?=[^>]*\brel\s*=\s*['\"]canonical['\"])[^>]*>\s*",
        "",
        text,
        flags=re.I,
    )
    text = re.sub(
        r"<meta\b(?=[^>]*\b(?:name|property)\s*=\s*['\"](?:og|twitter):)[^>]*>\s*",
        "",
        text,
        flags=re.I,
    )
    return text


def metadata(title, description, canonical, sitemap, llms_url, version):
    app_node = {
        "@type": "SoftwareApplication",
        "name": "dseams",
        "applicationCategory": "ScientificApplication",
        "operatingSystem": "Linux, macOS, Windows",
        "url": canonical,
        "citation": DOI,
    }
    code_node = {
        "@type": "SoftwareSourceCode",
        "name": "dseams-rs",
        "codeRepository": REPOSITORY,
        "programmingLanguage": "Rust",
        "url": REPOSITORY,
        "citation": DOI,
    }
    if version:
        app_node["softwareVersion"] = version
        code_node["version"] = version
    graph = {
        "@context": "https://schema.org",
        "@graph": [app_node, code_node],
    }
    escaped_title = html.escape(title, quote=True)
    escaped_description = html.escape(description, quote=True)
    escaped_url = html.escape(canonical, quote=True)
    sitemap_url = html.escape(sitemap, quote=True)
    llms_escaped = html.escape(llms_url, quote=True)
    return "\n".join(
        [
            START,
            f'<meta name="description" content="{escaped_description}">',
            f'<link rel="canonical" href="{escaped_url}">',
            f'<link rel="sitemap" type="application/xml" href="{sitemap_url}">',
            f'<link rel="alternate" type="text/plain" title="LLMs Index" href="{llms_escaped}">',
            '<meta property="og:type" content="website">',
            f'<meta property="og:site_name" content="{html.escape(SITE_NAME, quote=True)}">',
            f'<meta property="og:title" content="{escaped_title}">',
            f'<meta property="og:description" content="{escaped_description}">',
            f'<meta property="og:url" content="{escaped_url}">',
            f'<meta property="og:image" content="{SOCIAL_IMAGE}">',
            '<meta name="twitter:card" content="summary_large_image">',
            f'<meta name="twitter:title" content="{escaped_title}">',
            f'<meta name="twitter:description" content="{escaped_description}">',
            f'<meta name="twitter:image" content="{SOCIAL_IMAGE}">',
            '<script type="application/ld+json">'
            + json.dumps(graph, ensure_ascii=False, separators=(",", ":"))
            + "</script>",
            END,
        ]
    )


def publish_llms(root):
    llms_src = REPO_ROOT / "llms.txt"
    if not llms_src.is_file():
        raise ValueError(f"missing {llms_src}")
    llms_text = llms_src.read_text(encoding="utf-8")
    (root / "llms.txt").write_text(llms_text, encoding="utf-8")

    sections = [llms_text.strip()]
    readme = REPO_ROOT / "README.md"
    if readme.is_file():
        sections.append(
            "<!-- source: README.md -->\n\n"
            + readme.read_text(encoding="utf-8").strip()
        )
    docs_src = REPO_ROOT / "docs" / "orgmode"
    if docs_src.is_dir():
        for page in sorted(docs_src.rglob("*.org")):
            rel = page.relative_to(REPO_ROOT).as_posix()
            sections.append(
                f"<!-- source: {rel} -->\n\n"
                + page.read_text(encoding="utf-8").strip()
            )
    (root / "llms-full.txt").write_text(
        "\n\n---\n\n".join(sections) + "\n", encoding="utf-8"
    )


def apply(root, base_url):
    pages = sorted(root.rglob("*.html"))
    if not pages:
        raise ValueError(f"no HTML pages found in {root}")
    version = package_version()
    sitemap_url = canonical_url(base_url, Path("sitemap.xml"))
    llms_url = canonical_url(base_url, Path("llms.txt"))
    llms_full_url = canonical_url(base_url, Path("llms-full.txt"))

    titles = {}
    prepared = []
    for path in pages:
        text = remove_generated_metadata(
            path.read_text(encoding="utf-8", errors="replace")
        )
        relative = path.relative_to(root)
        title = page_title(text, relative)
        titles[title] = titles.get(title, 0) + 1
        prepared.append((path, relative, text, title))

    urls = []
    for path, relative, text, title in prepared:
        if titles[title] > 1:
            title = f"{title} ({relative.as_posix()})"
        description = f"{title}. {DESCRIPTION}"
        canonical = canonical_url(base_url, relative)
        title_tag = f"<title>{html.escape(title)}</title>"
        if re.search(r"<title\b[^>]*>.*?</title\s*>", text, re.I | re.S):
            text = re.sub(
                r"<title\b[^>]*>.*?</title\s*>",
                title_tag,
                text,
                count=1,
                flags=re.I | re.S,
            )
        else:
            text = re.sub(
                r"<head\b[^>]*>",
                lambda match: match.group(0) + "\n" + title_tag,
                text,
                count=1,
                flags=re.I,
            )
        block = metadata(
            title,
            description,
            canonical,
            sitemap_url,
            llms_url,
            version,
        )
        if not re.search(r"</head\s*>", text, re.I):
            raise ValueError(f"{relative} has no closing head element")
        text = re.sub(r"</head\s*>", block + "\n</head>", text, count=1, flags=re.I)
        path.write_text(text, encoding="utf-8")
        if relative.name != "404.html" and not re.search(
            r'<meta\b[^>]*name=["\']robots["\'][^>]*content=["\'][^"\']*noindex',
            text,
            re.I,
        ):
            urls.append(canonical)

    sitemap = ElementTree.Element(
        "urlset", xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"
    )
    for url in urls:
        node = ElementTree.SubElement(sitemap, "url")
        ElementTree.SubElement(node, "loc").text = url
    ElementTree.ElementTree(sitemap).write(
        root / "sitemap.xml", encoding="utf-8", xml_declaration=True
    )
    (root / "robots.txt").write_text(
        "User-agent: *\n"
        "Allow: /\n"
        "Content-Signal: search=yes, ai-input=yes, ai-train=yes\n"
        "\n"
        f"Sitemap: {sitemap_url}\n"
        "\n"
        f"# Documentation index: {llms_url}\n"
        f"# Full documentation: {llms_full_url}\n",
        encoding="utf-8",
    )
    publish_llms(root)


def attribute(text, element, key, value):
    pattern = (
        rf"<{element}\b(?=[^>]*\b{key}\s*=\s*['\"]{re.escape(value)}['\"])[^>]*>"
    )
    return re.search(pattern, text, re.I)


def content(tag):
    match = re.search(r'\bcontent\s*=\s*["\']([^"\']*)', tag.group(0), re.I)
    return html.unescape(match.group(1)).strip() if match else ""


def href(tag):
    match = re.search(r'\bhref\s*=\s*["\']([^"\']*)', tag.group(0), re.I)
    return html.unescape(match.group(1)).strip() if match else ""


def check(root):
    pages = sorted(root.rglob("*.html"))
    if not pages:
        raise ValueError(f"no HTML pages found in {root}")
    seen_titles = {}
    seen_descriptions = {}
    errors = []
    for path in pages:
        relative = path.relative_to(root)
        text = path.read_text(encoding="utf-8", errors="replace")
        title_match = re.search(
            r"<title\b[^>]*>\s*(.*?)\s*</title\s*>", text, re.I | re.S
        )
        description_match = attribute(text, "meta", "name", "description")
        canonical_match = attribute(text, "link", "rel", "canonical")
        required_og = [
            attribute(text, "meta", "property", name)
            for name in ("og:title", "og:description", "og:url", "og:image")
        ]
        required_twitter = [
            attribute(text, "meta", "name", name)
            for name in (
                "twitter:card",
                "twitter:title",
                "twitter:description",
                "twitter:image",
            )
        ]
        og_image = attribute(text, "meta", "property", "og:image")
        twitter_image = attribute(text, "meta", "name", "twitter:image")
        og_url = attribute(text, "meta", "property", "og:url")
        expected_canonical = canonical_url("https://rust.dseams.info/", relative)
        missing = []
        if not title_match or not re.sub(r"<[^>]+>", "", title_match.group(1)).strip():
            missing.append("title")
        if not description_match:
            missing.append("description")
        if not canonical_match:
            missing.append("canonical")
        elif href(canonical_match) != expected_canonical:
            missing.append(f"canonical={expected_canonical}")
        if not og_url or content(og_url) != expected_canonical:
            missing.append(f"og:url={expected_canonical}")
        if not all(required_og) or not all(content(tag) for tag in required_og if tag):
            missing.append("Open Graph tags")
        if not all(required_twitter) or not all(
            content(tag) for tag in required_twitter if tag
        ):
            missing.append("Twitter tags")
        if not og_image or content(og_image) != SOCIAL_IMAGE:
            missing.append(f"og:image={SOCIAL_IMAGE}")
        if not twitter_image or content(twitter_image) != SOCIAL_IMAGE:
            missing.append(f"twitter:image={SOCIAL_IMAGE}")
        if (
            DOI not in text
            or '"SoftwareApplication"' not in text
            or '"SoftwareSourceCode"' not in text
            or '"softwareVersion"' not in text
        ):
            missing.append("structured data")
        if missing:
            errors.append(f"{relative}: missing {', '.join(missing)}")
            continue
        title = html.unescape(re.sub(r"<[^>]+>", "", title_match.group(1))).strip()
        description = re.search(
            r'\bcontent\s*=\s*["\']([^"\']+)', description_match.group(0), re.I
        )
        description = html.unescape(description.group(1)).strip() if description else ""
        seen_titles.setdefault(title, []).append(relative)
        seen_descriptions.setdefault(description, []).append(relative)

    for label, values in (("title", seen_titles), ("description", seen_descriptions)):
        for value, paths in values.items():
            if not value:
                errors.append(f"{paths[0]}: empty {label}")
            elif len(paths) > 1:
                errors.append(
                    f"duplicate {label} on " + ", ".join(str(path) for path in paths)
                )
    for asset in ("sitemap.xml", "llms.txt", "llms-full.txt"):
        target = root / asset
        if not target.is_file() or target.stat().st_size == 0:
            errors.append(f"missing {asset}")
    robots = root / "robots.txt"
    if not robots.is_file():
        errors.append("missing robots.txt")
    else:
        rtext = robots.read_text(encoding="utf-8")
        if "Sitemap: https://rust.dseams.info/sitemap.xml" not in rtext:
            errors.append("robots.txt has no custom-domain sitemap")
        if "Content-Signal:" not in rtext:
            errors.append("robots.txt has no Content-Signal directive")
    if errors:
        raise ValueError("\n".join(errors))
    print(f"Search metadata ok ({len(pages)} HTML pages)")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("command", choices=("apply", "check"))
    parser.add_argument("root", type=Path)
    parser.add_argument("--base-url", default="https://rust.dseams.info/")
    args = parser.parse_args()
    try:
        if args.command == "apply":
            apply(args.root, args.base_url)
        else:
            check(args.root)
    except ValueError as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
