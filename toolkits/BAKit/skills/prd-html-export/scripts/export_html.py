# /// script
# requires-python = ">=3.10"
# dependencies = ["beautifulsoup4>=4.13", "markdown-it-py>=3", "mammoth>=1.11", "nh3>=0.3", "pillow>=10"]
# ///
"""Export a Markdown or Word requirements document to an offline HTML reader."""
import argparse
import base64
from html import escape
from io import BytesIO
from pathlib import Path
import re
from string import Template
import sys
from urllib.parse import unquote, urlsplit
from xml.etree import ElementTree

from bs4 import BeautifulSoup
from markdown_it import MarkdownIt
import mammoth
import nh3
from PIL import Image

ASSETS = Path(__file__).resolve().parents[1] / "assets"
HEADING = re.compile(r"^h[1-6]$")
RULE = re.compile(r"\b(?:constraints?|business rules?|ràng buộc|quy tắc nghiệp vụ)\b", re.I)
LABEL = re.compile(r"^(?:constraints?|business rules?|ràng buộc|quy tắc nghiệp vụ)\s*[:：]", re.I)
RULE_ID = re.compile(r"^(?:BR|CON|C)-\d+\b", re.I)


def warn(message):
    print(f"Warning: {message}", file=sys.stderr)


def read_document(source):
    if source.suffix.lower() == ".docx":
        with source.open("rb") as stream:
            result = mammoth.convert_to_html(stream, external_file_access=False,
                                             style_map="p[style-name='Title'] => h1:fresh")
        for message in result.messages:
            warn(message.message)
        raw = result.value
    else:
        markdown = MarkdownIt("commonmark").enable(["table", "strikethrough"])
        raw = markdown.render(source.read_text(encoding="utf-8-sig"))

    # Keep BA anchors and tables. Only the exporter supplies scripts, styles and image URLs.
    attrs = nh3.ALLOWED_ATTRIBUTES.copy()
    attrs.update({"*": {"id", "title"}, "code": {"class"}, "a": {"href", "name"}})
    clean = nh3.clean(raw, attributes=attrs, url_schemes={"http", "https", "mailto", "data"})
    doc = BeautifulSoup(clean, "html.parser")
    for link in doc.select("a"):
        if link.has_attr("name") and not link.has_attr("id"):
            link["id"] = link["name"]
        if link.get("href", "").lower().startswith("data:"):
            del link["href"]
        link.attrs.pop("name", None)
    return doc


def text(node):
    return " ".join(node.stripped_strings)


def diagrams(doc, root):
    for code in doc.select("pre > code.language-mermaid"):
        block = code.parent
        previous = block.find_previous_sibling()
        anchor = previous.find("a", id=True) if previous else None
        key = anchor["id"] if anchor else ""
        for ext in ("svg", "png"):
            path = Path("BA/diagrams") / f"{key}.{ext}"
            if re.fullmatch(r"[\w.-]+", key) and (root / path).is_file():
                block.replace_with(doc.new_tag("img", src=path.as_posix(), alt=key))
                break
        else:
            warn(f"No local rendering for Mermaid diagram {key!r}, retained source code")


def screen_grids(doc):
    """Pair each image with the caption below it before the columns wrap."""
    for table in doc.find_all("table"):
        rows = [row.find_all(["td", "th"], recursive=False) for row in table.find_all("tr")]
        if len(rows) != 2 or len(rows[0]) != len(rows[1]) or not table.img:
            continue
        pairs = list(zip(*rows))
        if any(text(top) or len(top.find_all("img")) > 1 or bottom.img
               or (not top.img and text(bottom)) for top, bottom in pairs):
            continue
        gallery = doc.new_tag("div", attrs={"class": "screens"})
        for top, bottom in pairs:
            if top.img:
                figure = doc.new_tag("figure")
                if not top.img.get("alt"):
                    top.img["alt"] = text(bottom)
                figure.extend(list(top.contents))
                bottom.name, bottom.attrs = "figcaption", {}
                figure.append(bottom)
                gallery.append(figure)
        table.replace_with(gallery)


def image_bytes(src, root, asset_root):
    if src.startswith("data:image/") and ";base64," in src:
        return base64.b64decode(src.split(",", 1)[1], validate=True)
    url = urlsplit(src)
    path = (root / unquote(url.path)).resolve()
    if url.scheme or url.netloc or not path.is_relative_to(asset_root):
        raise ValueError("remote or outside the asset directory")
    return path.read_bytes()


def embed_images(doc, root, asset_root):
    count = 0
    for img in doc.find_all("img"):
        src = img.get("src", "")
        alt = img.get("alt") or ("Image" if src.startswith("data:") else Path(src).stem)
        try:
            data = image_bytes(src, root, asset_root)
            if data.lstrip().startswith(b"<"):
                if ElementTree.fromstring(data).tag.split("}")[-1] != "svg":
                    raise ValueError("expected an SVG")
                mime, portrait, small = "image/svg+xml", False, False
            else:
                with Image.open(BytesIO(data)) as picture:
                    mime = Image.MIME[picture.format]
                    portrait = picture.height > picture.width * 1.25
                    small = picture.width <= 160 and picture.height <= 160
                    picture.verify()
        except (OSError, ValueError, KeyError, ElementTree.ParseError, Image.DecompressionBombError) as error:
            warn(f"Cannot embed {src[:120]} ({error})")
            missing = doc.new_tag("span", attrs={"class": "missing"})
            missing.string = f"Image unavailable · {alt}"
            img.replace_with(missing)
            continue

        figure = img.find_parent("figure")
        cell = img.find_parent(["td", "th"])
        if figure and not portrait:
            figure["class"] = "wide"
        component = small or "/elements/" in src or img.get("height") in ("24", "32", "48")
        kind = "component" if component and not figure else "portrait" if portrait else "landscape"
        if cell and kind != "component":
            cell["class"] = "illustrated"
        img.attrs.pop("width", None)
        img.attrs.pop("height", None)
        img["class"], img["alt"] = kind, alt
        img["src"] = f"data:{mime};base64,{base64.b64encode(data).decode('ascii')}"
        count += 1
    return count


def rule_row(row, in_section):
    cells = [text(cell) for cell in row.find_all(["td", "th"], recursive=False)]
    table = row.find_parent("table")
    if not cells or row.th or not table:
        return None
    header = table.find("tr")
    labels = [text(cell) for cell in header.find_all(["td", "th"], recursive=False)]
    # Word tables can have a first row of plain cells instead of header cells.
    if header is row and (any(RULE.search(s) for s in labels) or
                          cells[0].casefold() in {"rule id", "id", "mã", "stt"}):
        return None
    if in_section or RULE_ID.match(cells[0]) or RULE.fullmatch(cells[0]):
        return " · ".join(filter(None, cells))
    for index, label in enumerate(labels):
        if RULE.search(label) and index < len(cells) and cells[index] not in ("", "-", "—"):
            return " · ".join(dict.fromkeys([cells[0], cells[index]]))
    return None


def sidebar(doc):
    ids = {tag["id"] for tag in doc.select("[id]")}

    def target(node, base):
        if not node.get("id"):
            slug = re.sub(r"[^\w\s-]", "", base.lower()).strip().replace(" ", "-") or "section"
            key, n = slug, 1
            while key in ids:
                key = f"{slug}-{n}"
                n += 1
            ids.add(key)
            node["id"] = key
        return "#" + escape(node["id"], quote=True)

    bookmarks, constraints = [], []
    section_depth = None
    for node in doc.find_all(["h1", "h2", "h3", "h4", "h5", "h6", "tr", "p", "li"]):
        if node.find_parent(["tr", "li"]):
            continue
        value = text(node)
        if not value:
            continue
        if HEADING.match(node.name):
            depth = int(node.name[1])
            if section_depth and depth <= section_depth:
                section_depth = None
            if not section_depth and RULE.search(value):
                section_depth = depth
            href = target(node, value)
            bookmarks.append(f'<a class="level-{depth}" href="{href}">{escape(value)}</a>')
            continue
        if node.name == "tr":
            value = rule_row(node, section_depth)
        elif not section_depth and not LABEL.match(value) and not RULE_ID.match(value):
            continue
        if value:
            href = target(node, f"constraint-{len(constraints) + 1}")
            constraints.append(f'<a href="{href}">{escape(value)}</a>')
    return bookmarks, constraints


def export(source, output, asset_root):
    doc = read_document(source)
    if not doc.find(HEADING):
        heading = doc.new_tag("h1")
        heading.string = source.stem
        doc.insert(0, heading)
    title = text(doc.find(HEADING)) or source.stem
    diagrams(doc, source.parent)
    screen_grids(doc)
    count = embed_images(doc, source.parent, asset_root)
    bookmarks, constraints = sidebar(doc)
    for table in doc.find_all("table"):
        table.wrap(doc.new_tag("div", attrs={"class": "table-wrap"}))
    for link in doc.select('a[href^="#"]'):
        fragment = unquote(link["href"][1:])
        if fragment and not doc.find(id=fragment):
            warn(f"Missing link target #{fragment}")

    page = Template((ASSETS / "reader.html").read_text(encoding="utf-8")).substitute(
        title=escape(title), content=str(doc), bookmarks="\n".join(bookmarks),
        constraints="\n".join(constraints), sections=len(bookmarks), rules=len(constraints))
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(page, encoding="utf-8")
    print(f"{output} · {count} images · {len(bookmarks)} bookmarks · {len(constraints)} constraints")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("-o", "--output", type=Path)
    parser.add_argument("--asset-root", type=Path, help="Allowed image directory (default: source folder)")
    args = parser.parse_args()
    source = args.input.resolve()
    output = args.output or source.with_suffix(".html")
    if not source.is_file() or source.suffix.lower() not in {".md", ".markdown", ".docx"}:
        parser.error("Provide a Markdown or DOCX file")
    if output.suffix.lower() != ".html" or output.resolve() == source:
        parser.error("Choose a separate .html output path")
    export(source, output, (args.asset_root or source.parent).resolve())


if __name__ == "__main__":
    main()
