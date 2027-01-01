#!/usr/bin/env python3
"""Add and validate search and plain-text index metadata on generated documentation pages."""

import argparse
import hashlib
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
AGENT_SKILLS_SCHEMA = "https://schemas.agentskills.io/discovery/0.2.0/schema.json"
SKILL_SLUG = "dseams-rs"
START = "<!-- dseams-seo:start -->"
END = "<!-- dseams-seo:end -->"
REPO_ROOT = Path(__file__).resolve().parent.parent
SECURITY_TXT_SRC = REPO_ROOT / "docs" / ".well-known" / "security.txt"

WEBMCP_JS = """/* Client-side WebMCP tool registration for dseams Rust documentation. */
(function () {
  "use strict";
  function detectHost(win) {
    if (!win) return null;
    if (win.navigator && win.navigator.modelContext && typeof win.navigator.modelContext.registerTool === "function") return win.navigator.modelContext;
    if (win.document && win.document.modelContext && typeof win.document.modelContext.registerTool === "function") return win.document.modelContext;
    if (win.toolManager && typeof win.toolManager.registerTool === "function") return win.toolManager;
    return null;
  }
  function resolveRoot(doc, win) {
    var alt = doc && doc.querySelector ? doc.querySelector('link[rel="alternate"][type="text/plain"]') : null;
    if (alt && alt.getAttribute("href")) return alt.getAttribute("href").replace(/[^/]+$/, "");
    return (win && win.location ? win.location.origin + "/" : "/");
  }
  function readOverview(win) {
    var doc = win && win.document;
    var root = resolveRoot(doc, win);
    var desc = doc && doc.querySelector ? doc.querySelector('meta[name="description"]') : null;
    var canon = doc && doc.querySelector ? doc.querySelector('link[rel="canonical"]') : null;
    return {
      project: "dseams-rs",
      title: doc ? doc.title : "",
      description: (desc && desc.getAttribute("content")) || "",
      canonicalUrl: (canon && canon.getAttribute("href")) || (win && win.location ? win.location.href : ""),
      siteUrl: root,
      repository: "https://github.com/d-SEAMS/dseams-rs",
      llmsTxtUrl: root + "llms.txt",
      llmsFullTxtUrl: root + "llms-full.txt",
      agentSkillsUrl: root + ".well-known/agent-skills/index.json"
    };
  }
  function parseLlms(text) {
    var out = [], lines = String(text || "").split(/\\r?\\n/);
    for (var i = 0; i < lines.length; i++) {
      var m = lines[i].match(/^\\s*-\\s+\\[([^\\]]+)\\]\\(([^)]+)\\)(?::\\s*(.*))?$/);
      if (m) out.push({ title: m[1].trim(), url: m[2].trim(), summary: (m[3] || "").trim() });
    }
    return out;
  }
  function readSections(win) {
    var doc = win && win.document;
    var c = doc && (doc.querySelector('article, main, [role="main"]') || doc.body);
    if (!c || !c.querySelectorAll) return [];
    var hs = c.querySelectorAll("h1, h2, h3, h4"), base = win.location.href.split("#")[0], out = [];
    for (var i = 0; i < hs.length; i++) {
      var el = hs[i], t = (el.textContent || "").replace(/\\s+/g, " ").trim();
      var id = el.id || (el.closest && el.closest("section[id]") ? el.closest("section[id]").id : "");
      if (t) out.push({ level: Number(el.tagName.slice(1)), id: id, text: t, href: id ? base + "#" + id : base });
    }
    return out;
  }
  function register(win) {
    var host = detectHost(win);
    if (!host) return null;
    var ctrl = typeof AbortController === "function" ? new AbortController() : null;
    var cache = null;
    async function pages() {
      if (cache !== null) return cache;
      try {
        var r = await win.fetch(readOverview(win).llmsTxtUrl);
        cache = r.ok ? parseLlms(await r.text()) : [];
      } catch (_e) { cache = []; }
      return cache;
    }
    var tools = [
      {
        name: "get_documentation_overview",
        description: "Return project metadata, canonical URL, repository, and discovery endpoints for dseams-rs documentation.",
        inputSchema: { type: "object", properties: {}, additionalProperties: false },
        annotations: { readOnlyHint: true, idempotentHint: true, openWorldHint: false },
        async execute() { return readOverview(win); }
      },
      {
        name: "list_documentation_pages",
        description: "List or search pages indexed in llms.txt by keyword.",
        inputSchema: { type: "object", properties: { query: { type: "string" }, limit: { type: "integer", minimum: 1, maximum: 50 } }, additionalProperties: false },
        annotations: { readOnlyHint: true, idempotentHint: true, openWorldHint: false },
        async execute(args) {
          var q = String((args && args.query) || "").trim().toLowerCase();
          var lim = Math.min(50, Math.max(1, Number(args && args.limit) || 20));
          var all = await pages(), terms = q ? q.split(/\\s+/).filter(Boolean) : [];
          var matched = terms.length ? all.filter(function (p) { var h = (p.title + " " + p.url + " " + p.summary).toLowerCase(); return terms.every(function (t) { return h.indexOf(t) !== -1; }); }) : all;
          return { query: q, total: matched.length, pages: matched.slice(0, lim) };
        }
      },
      {
        name: "get_current_page_sections",
        description: "Return the heading outline of the currently open documentation page.",
        inputSchema: { type: "object", properties: {}, additionalProperties: false },
        annotations: { readOnlyHint: true, idempotentHint: true, openWorldHint: false },
        async execute() { var o = readOverview(win); return { title: o.title, canonicalUrl: o.canonicalUrl, sections: readSections(win) }; }
      }
    ];
    for (var i = 0; i < tools.length; i++) {
      try { ctrl ? host.registerTool(tools[i], { signal: ctrl.signal }) : host.registerTool(tools[i]); } catch (_e) {}
    }
    if (ctrl && win.addEventListener) win.addEventListener("pagehide", function () { ctrl.abort(); }, { once: true });
  }
  if (typeof window !== "undefined") register(window);
})();
"""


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
        r"<meta\b(?=[^>]*\bname\s*=\s*['\"](?:description|color-scheme)['\"])[^>]*>\s*",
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
    text = re.sub(
        r"<script\b[^>]*\bsrc\s*=\s*['\"][^'\"]*webmcp\.js['\"][^>]*></script>\s*",
        "",
        text,
        flags=re.I,
    )
    return text


def metadata(title, description, canonical, sitemap, index_url, version, rel_prefix=""):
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
    index_escaped = html.escape(index_url, quote=True)
    webmcp_escaped = html.escape(rel_prefix + "webmcp.js", quote=True)
    return "\n".join(
        [
            START,
            '<meta name="color-scheme" content="light dark">',
            f'<meta name="description" content="{escaped_description}">',
            f'<link rel="canonical" href="{escaped_url}">',
            f'<link rel="sitemap" type="application/xml" href="{sitemap_url}">',
            f'<link rel="alternate" type="text/plain" title="Manual index" href="{index_escaped}">',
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
            f'<script defer src="{webmcp_escaped}"></script>',
            END,
        ]
    )


def publish_agent_assets(root, base_url):
    (root / "webmcp.js").write_text(WEBMCP_JS, encoding="utf-8")
    if not SECURITY_TXT_SRC.is_file():
        raise ValueError(f"missing {SECURITY_TXT_SRC}")
    well_known = root / ".well-known"
    well_known.mkdir(parents=True, exist_ok=True)
    (well_known / "security.txt").write_text(
        SECURITY_TXT_SRC.read_text(encoding="utf-8"), encoding="utf-8"
    )
    base = base_url.rstrip("/") + "/"
    skill_dir = well_known / "agent-skills" / SKILL_SLUG
    skill_dir.mkdir(parents=True, exist_ok=True)
    skill_body = (
        f"---\n"
        f"name: {SKILL_SLUG}\n"
        f'description: "Use {SITE_NAME} ({base}) to look up Rust API docs and guides for d-SEAMS."\n'
        f"---\n\n"
        f"# {SITE_NAME}\n\n"
        f"{DESCRIPTION}\n\n"
        f"## Discovery Endpoints\n\n"
        f"- Documentation index: {base}llms.txt\n"
        f"- Full plain-text manual: {base}llms-full.txt\n"
        f"- Sitemap: {base}sitemap.xml\n"
        f"- Source repository: {REPOSITORY}\n"
        f"- Citation DOI: {DOI}\n"
    )
    skill_bytes = skill_body.encode("utf-8")
    (skill_dir / "SKILL.md").write_bytes(skill_bytes)
    digest = "sha256:" + hashlib.sha256(skill_bytes).hexdigest()
    index = {
        "$schema": AGENT_SKILLS_SCHEMA,
        "skills": [
            {
                "name": SKILL_SLUG,
                "type": "skill-md",
                "description": DESCRIPTION,
                "url": f"{base}.well-known/agent-skills/{SKILL_SLUG}/SKILL.md",
                "digest": digest,
            }
        ],
    }
    (well_known / "agent-skills" / "index.json").write_text(
        json.dumps(index, indent=2) + "\n", encoding="utf-8"
    )


def publish_text_index(root):
    index_src = REPO_ROOT / "llms.txt"
    if not index_src.is_file():
        raise ValueError(f"missing {index_src}")
    index_text = index_src.read_text(encoding="utf-8")
    (root / "llms.txt").write_text(index_text, encoding="utf-8")

    sections = [index_text.strip()]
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
    index_url = canonical_url(base_url, Path("llms.txt"))
    full_index_url = canonical_url(base_url, Path("llms-full.txt"))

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
            index_url,
            version,
            "../" * (len(relative.parts) - 1),
        )
        if not re.search(r"</head\s*>", text, re.I):
            raise ValueError(f"{relative} has no closing head element")
        text = re.sub(
            r"</head\s*>",
            lambda _m, b=block: b + "\n</head>",
            text,
            count=1,
            flags=re.I,
        )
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
        f"# Documentation index: {index_url}\n"
        f"# Full documentation: {full_index_url}\n",
        encoding="utf-8",
    )
    publish_text_index(root)
    publish_agent_assets(root, base_url)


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
        if not attribute(text, "meta", "name", "color-scheme"):
            missing.append("color-scheme")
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
    for asset in (
        "sitemap.xml",
        "llms.txt",
        "llms-full.txt",
        "webmcp.js",
        ".well-known/security.txt",
        ".well-known/agent-skills/index.json",
        f".well-known/agent-skills/{SKILL_SLUG}/SKILL.md",
    ):
        target = root / asset
        if not target.is_file() or target.stat().st_size == 0:
            errors.append(f"missing {asset}")
    idx_path = root / ".well-known/agent-skills/index.json"
    skill_path = root / f".well-known/agent-skills/{SKILL_SLUG}/SKILL.md"
    if idx_path.is_file() and skill_path.is_file():
        idx = json.loads(idx_path.read_text(encoding="utf-8"))
        expected_digest = "sha256:" + hashlib.sha256(skill_path.read_bytes()).hexdigest()
        if idx.get("skills", [{}])[0].get("digest") != expected_digest:
            errors.append("agent-skills index.json digest mismatch")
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
