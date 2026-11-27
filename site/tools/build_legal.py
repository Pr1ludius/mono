#!/usr/bin/env python3
"""Render Mono's legal documents into the website's pages.

    python3 site/tools/build_legal.py

Reads  legal/{terms,privacy,aup}.{en,ru}.md and NOTICE.md  (repository root)
Writes site/terms.html, site/privacy.html, site/aup.html, site/license.html

Each page holds both languages; site/main.js shows one (EN/RU switch, default from the
browser language). The footer and icon sprite are copied from site/index.html, so the
pages stay in step with the home page. Standard library only, no dependencies.

Re-run it whenever the Markdown changes, e.g. after filling in the placeholders.
"""

import html
import os
import re
import sys

SITE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = os.path.dirname(SITE)

DOCS = [
    # page, source stem, nav labels (en, ru), meta descriptions (en, ru)
    ("terms", "terms", ("Terms", "Условия"),
     "The rules for using Mono, the free and open-source calendar.",
     "Правила пользования Mono — бесплатным календарём с открытым кодом."),
    ("privacy", "privacy", ("Privacy", "Конфиденциальность"),
     "How Mono handles information: your calendar stays on your device.",
     "Как Mono обращается с информацией: ваш календарь остаётся на вашем устройстве."),
    ("aup", "aup", ("Acceptable use", "Правила"),
     "What is and isn't allowed when you share Mono links or distribute Mono builds.",
     "Что можно и чего нельзя делать со ссылками Mono и сборками Mono."),
    ("license", None, ("License", "Лицензия"),
     "Mono is free software under the GNU GPL v3 or later. The Mono name and icon are reserved.",
     "Mono — свободная программа по лицензии GNU GPL v3 или более поздней. Название и значок Mono защищены."),
]

UI = {
    "en": {
        "eyebrow": "Legal",
        "toc": "On this page",
        "related": "Related",
        "license_title": "License",
        "license_intro": (
            "Mono’s source code is free software, licensed under the GNU General Public License, "
            "version 3 or (at your option) any later version. The name “Mono” and its icon are "
            "reserved, as explained below."
        ),
        "license_full": "Read the full GNU GPL v3",
        "license_gnu": "GPL at gnu.org",
        "notice_heading": "Copyright notice",
    },
    "ru": {
        "eyebrow": "Документы",
        "toc": "Содержание",
        "related": "Другие документы",
        "license_title": "Лицензия",
        "license_intro": (
            "Исходный код Mono — свободная программа, распространяемая на условиях Стандартной "
            "общественной лицензии GNU версии 3 или, по вашему выбору, любой более поздней версии. "
            "Название «Mono» и его значок защищены — подробности ниже."
        ),
        "license_full": "Полный текст GNU GPL v3 (англ.)",
        "license_gnu": "GPL на gnu.org",
        "notice_heading": "Уведомление об авторских правах",
    },
}

DATE_LABELS = ("**Effective date:**", "**Дата вступления в силу:**")


# ---------------------------------------------------------------- inline Markdown

def esc(s):
    """Escape text content."""
    return html.escape(s, quote=False)


def attr(s):
    """Escape an attribute value."""
    return html.escape(s, quote=True)


def link_target(url, lang):
    """Markdown links between the documents point at the HTML pages."""
    m = re.fullmatch(r"(terms|privacy|aup)\.(en|ru)\.md(#.*)?", url)
    if m:
        return f"{m.group(1)}.html?lang={m.group(2)}{m.group(3) or ''}"
    if url in ("LICENSE", "../LICENSE"):
        return "LICENSE.txt"
    if url in ("NOTICE.md", "../NOTICE.md"):
        return "license.html"
    return url


def inline(text, lang):
    stash = []

    def keep(fragment):
        stash.append(fragment)
        return f"\x00{len(stash) - 1}\x00"

    def code(m):
        body = m.group(1)
        tag = f"<code>{esc(body)}</code>"
        if body == "LICENSE":
            return keep(f'<a href="LICENSE.txt">{tag}</a>')
        if body == "NOTICE.md":
            return keep(f'<a href="license.html">{tag}</a>')
        return keep(tag)

    text = re.sub(r"`([^`]+)`", code, text)
    text = re.sub(
        r"\[([^\]]+)\]\(([^)\s]+)\)",
        lambda m: keep(f'<a href="{attr(link_target(m.group(2), lang))}">{inline(m.group(1), lang)}</a>'),
        text,
    )
    text = re.sub(r"<(https?://[^>\s]+)>", lambda m: keep(f'<a href="{attr(m.group(1))}">{esc(m.group(1))}</a>'), text)
    text = esc(text)

    def url(m):
        u = m.group(0)
        tail = ""
        while u and u[-1] in ".,;:!?)»":
            tail = u[-1] + tail
            u = u[:-1]
        return keep(f'<a href="{u}">{u}</a>') + tail

    text = re.sub(r"https?://[^\s<\"]+", url, text)
    text = re.sub(
        r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+",
        lambda m: keep(f'<a href="mailto:{m.group(0)}">{m.group(0)}</a>'),
        text,
    )
    text = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", text)
    text = re.sub(r"(?<![*\w])\*(?!\s)(.+?)(?<!\s)\*(?![*\w])", r"<em>\1</em>", text)
    while "\x00" in text:
        text = re.sub(r"\x00(\d+)\x00", lambda m: stash[int(m.group(1))], text)
    return text


# ---------------------------------------------------------------- block Markdown

def join_lines(lines, lang):
    """Join a paragraph's lines; a trailing backslash is a hard line break."""
    out = []
    for i, line in enumerate(lines):
        hard = line.endswith("\\")
        piece = inline(line[:-1] if hard else line, lang)
        out.append(piece + ("<br>\n" if hard and i < len(lines) - 1 else ("" if i == len(lines) - 1 else " ")))
    return "".join(out)


def blocks(lines, lang, ids, toc, h_offset=0):
    """Convert Markdown lines to HTML. ## headings are collected into `toc`."""
    out = []
    i = 0
    n = len(lines)
    while i < n:
        line = lines[i].rstrip()
        if not line.strip():
            i += 1
            continue
        m = re.match(r"^(#{2,4})\s+(.*)$", line)
        if m:
            level = len(m.group(1)) - h_offset
            title = m.group(2).strip()
            num = re.match(r"^(\d+)\.", title)
            base = f"s{num.group(1)}" if num else (re.sub(r"[^a-z0-9]+", "-", title.lower()).strip("-") or f"h{len(ids)}")
            hid = f"{lang}-{base}"
            while hid in ids:
                hid += "-x"
            ids.add(hid)
            if level == 2:
                toc.append((hid, title))
            out.append(f'<h{level} id="{hid}">{inline(title, lang)}</h{level}>')
            i += 1
            continue
        if line.startswith(">"):
            quote = []
            while i < n and lines[i].startswith(">"):
                quote.append(re.sub(r"^>\s?", "", lines[i].rstrip()))
                i += 1
            out.append(f'<div class="summary">\n{blocks(quote, lang, ids, [], h_offset)}\n</div>')
            continue
        lm = re.match(r"^(\s*)([-*]|\d+\.)\s+(.*)$", line)
        if lm:
            ordered = lm.group(2)[0].isdigit()
            tag = "ol" if ordered else "ul"
            items = []
            while i < n:
                cur = lines[i].rstrip()
                im = re.match(r"^\s*([-*]|\d+\.)\s+(.*)$", cur)
                if im and ((im.group(1)[0].isdigit()) == ordered):
                    items.append([im.group(2)])
                    i += 1
                elif cur.startswith("  ") and cur.strip() and items:
                    items[-1].append(cur.strip())
                    i += 1
                else:
                    break
            lis = "\n".join(f"<li>{join_lines(it, lang)}</li>" for it in items)
            out.append(f"<{tag}>\n{lis}\n</{tag}>")
            continue
        para = []
        while i < n and lines[i].strip() and not re.match(r"^(#{1,4}\s|>|\s*([-*]|\d+\.)\s)", lines[i]):
            para.append(lines[i].rstrip())
            i += 1
        out.append(f"<p>{join_lines(para, lang)}</p>")
    return "\n".join(out)


def parse_doc(md, lang):
    lines = md.splitlines()
    title = ""
    date = ""
    body = []
    for line in lines:
        if not title and line.startswith("# "):
            title = line[2:].strip()
            continue
        if not date and line.startswith(DATE_LABELS):
            date = line
            continue
        body.append(line)
    ids, toc = set(), []
    content = blocks(body, lang, ids, toc)
    date_html = inline(date, lang) if date else ""
    return title, date_html, content, toc


def parse_notice(md):
    """NOTICE.md has '## English' and '## Русский' halves with ### subsections."""
    parts = re.split(r"^## (English|Русский)\s*$", md, flags=re.M)
    halves = {}
    for k in range(1, len(parts), 2):
        lang = "en" if parts[k] == "English" else "ru"
        halves[lang] = parts[k + 1]
    out = {}
    for lang, text in halves.items():
        ids, toc = set(), []
        lines = text.strip("\n").splitlines()
        content = blocks(lines, lang, ids, toc, h_offset=1)
        out[lang] = content
    return out


# ---------------------------------------------------------------- page template

def extract(pattern, text, what):
    m = re.search(pattern, text, flags=re.S)
    if not m:
        sys.exit(f"build_legal: could not find the {what} in site/index.html")
    return m.group(0)


def toc_html(lang, toc):
    items = "\n".join(f'<li><a href="#{hid}">{inline(t, lang)}</a></li>' for hid, t in toc)
    label = UI[lang]["toc"]
    return (
        f'<nav class="toc glass" aria-labelledby="{lang}-toc-h"><h2 id="{lang}-toc-h">{label}</h2><ol>\n{items}\n</ol></nav>',
        f'<details class="toc-m glass"><summary>{label}<svg class="i" aria-hidden="true"><use href="#i-chev-d"/></svg></summary><ol>\n{items}\n</ol></details>',
    )


def related(page, lang):
    links = []
    for p, _src, labels, _de, _dr in DOCS:
        if p == page:
            continue
        name = {"terms": ("Terms of Use", "Условия использования"),
                "privacy": ("Privacy Policy", "Политика конфиденциальности"),
                "aup": ("Acceptable Use Policy", "Правила допустимого использования"),
                "license": ("License", "Лицензия")}[p][0 if lang == "en" else 1]
        links.append(f'<a href="{p}.html">{name}</a>')
    return f'<p class="doc-foot">{UI[lang]["related"]}: ' + " · ".join(links) + "</p>"


def article(page, lang, title, date_html, content, toc, intro=""):
    meta = f'<div class="doc-meta"><span class="pill glass">{date_html}</span></div>' if date_html else ""
    lang_attr = ' lang="ru"' if lang == "ru" else ""
    if toc and len(toc) >= 4:
        side, mobile = toc_html(lang, toc)
        layout = f'<div class="doc-layout">\n{side}\n<div>\n{mobile}\n<div class="prose glass">\n{content}\n</div>\n{related(page, lang)}\n</div>\n</div>'
    else:
        layout = f'<div class="prose glass">\n{intro}{content}\n</div>\n{related(page, lang)}'
    return (
        f'<article class="doc wrap" data-l="{lang}"{lang_attr} aria-labelledby="{lang}-title">\n'
        f'<header class="doc-head">\n<p class="eyebrow">{UI[lang]["eyebrow"]}</p>\n'
        f'<h1 id="{lang}-title">{inline(title, lang)}</h1>\n{meta}\n</header>\n{layout}\n</article>'
    )


def nav(page):
    items = []
    for p, _src, (en, ru), _de, _dr in DOCS:
        cur = ' aria-current="page"' if p == page else ""
        items.append(f'<li><a href="{p}.html"{cur}><span data-l="en">{en}</span><span data-l="ru" lang="ru">{ru}</span></a></li>')
    return "\n      ".join(items)


def page_html(page, titles, desc, articles, sprite, backdrop, footer, sources):
    en_title, ru_title = titles
    de, dr = desc
    return f"""<!doctype html>
<html lang="en" data-lang="en" data-page="{page}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
  <meta http-equiv="Content-Security-Policy" content="default-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; connect-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'">
  <meta name="referrer" content="strict-origin-when-cross-origin">
  <title data-tr data-ru-text="{attr(ru_title)} — Mono">{esc(en_title)} — Mono</title>
  <meta name="description" content="{attr(de)}" data-tr data-ru-content="{attr(dr)}">
  <meta name="theme-color" content="#121214">
  <meta name="color-scheme" content="dark light">
  <link rel="icon" href="assets/favicon.svg" type="image/svg+xml">
  <link rel="icon" href="assets/favicon-192.png" sizes="192x192" type="image/png">
  <link rel="apple-touch-icon" href="assets/apple-touch-icon.png">
  <link rel="stylesheet" href="style.css">
  <script src="main.js"></script>
</head>
<body>
<!--
  Generated by site/tools/build_legal.py from {sources}.
  Edit the Markdown, then run:  python3 site/tools/build_legal.py
  These texts are templates written by an AI. Have a lawyer review them before you publish
  (see legal/README.md).
-->

{sprite}

<a class="skip" href="#main"><span data-l="en">Skip to content</span><span data-l="ru" lang="ru">Перейти к содержанию</span></a>

{backdrop}

<header class="nav glass">
  <a class="brand" href="index.html"><img src="assets/icon-192.png" alt="" width="34" height="34">Mono</a>
  <nav class="nav-mid" aria-label="Documents" data-tr data-ru-aria-label="Документы">
    <ul class="nav-links">
      {nav(page)}
    </ul>
  </nav>
  <div class="nav-tools">
    <div class="seg" role="group" aria-label="Language" data-tr data-ru-aria-label="Язык">
      <button type="button" data-set-lang="en" aria-pressed="true" lang="en">EN</button>
      <button type="button" data-set-lang="ru" aria-pressed="false" lang="ru">RU</button>
    </div>
    <button type="button" class="icon-btn" data-theme-toggle aria-label="Switch to light theme">
      <svg class="i to-light" aria-hidden="true"><use href="#i-sun"/></svg>
      <svg class="i to-dark" aria-hidden="true"><use href="#i-moon"/></svg>
    </button>
  </div>
</header>

<main id="main">
{articles}
</main>

{footer}

</body>
</html>
"""


def main():
    index = open(os.path.join(SITE, "index.html"), encoding="utf-8").read()
    sprite = extract(r'<svg class="sprite".*?</svg>\n', index, "icon sprite").rstrip()
    backdrop = extract(r'<div class="backdrop".*?<div class="grain"></div>\s*</div>', index, "backdrop")
    footer = extract(r'<footer class="footer">.*?</footer>', index, "footer")

    written = []
    for page, src, labels, de, dr in DOCS:
        arts = []
        if src:
            titles = []
            for lang in ("en", "ru"):
                path = os.path.join(REPO, "legal", f"{src}.{lang}.md")
                title, date_html, content, toc = parse_doc(open(path, encoding="utf-8").read(), lang)
                titles.append(re.sub(r"^Mono\s+|\s+Mono$", "", title))
                arts.append(article(page, lang, title, date_html, content, toc))
            sources = f"legal/{src}.en.md and legal/{src}.ru.md"
        else:
            notice = parse_notice(open(os.path.join(REPO, "NOTICE.md"), encoding="utf-8").read())
            titles = [UI["en"]["license_title"], UI["ru"]["license_title"]]
            for lang in ("en", "ru"):
                u = UI[lang]
                intro = (
                    f'<p>{u["license_intro"]}</p>\n'
                    f'<div class="doc-actions">'
                    f'<a class="btn btn-primary" href="LICENSE.txt">{u["license_full"]}</a>'
                    f'<a class="btn btn-glass glass" href="https://www.gnu.org/licenses/gpl-3.0.html">{u["license_gnu"]}</a>'
                    f'</div>\n<h2 id="{lang}-notice">{u["notice_heading"]}</h2>\n'
                )
                arts.append(article(page, lang, u["license_title"], "", notice[lang], [], intro))
            sources = "NOTICE.md (the full licence text is LICENSE.txt, a copy of ../LICENSE)"
        out = page_html(page, titles, (de, dr), "\n\n".join(arts), sprite, backdrop, footer, sources)
        with open(os.path.join(SITE, f"{page}.html"), "w", encoding="utf-8") as f:
            f.write(out)
        written.append(f"site/{page}.html")
    print("Wrote " + ", ".join(written))


if __name__ == "__main__":
    main()
