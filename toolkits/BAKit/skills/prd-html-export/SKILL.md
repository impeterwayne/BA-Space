---
name: prd-html-export
description: "Export an existing Markdown or Word (.docx) PRD or SRS to a single offline HTML file with light and dark modes, large inline screenshots and a searchable right sidebar for constraints and bookmarks. Use for PRD to HTML, xuất HTML, or /ba-export-html."
---

# PRD to HTML

Use the document the user named. If omitted, look for a unique PRD in the project or BAKit's `docs/project-srs.md`. Ask which source to use if ambiguous. Export the existing content without rewriting the source or inventing missing requirements.

Run the script relative to this skill's directory. In a deployed BAKit project use

```bash
uv run .agents/skills/prd-html-export/scripts/export_html.py docs/project-prd.md
```

With Python 3.10+ and no `uv`, install `beautifulsoup4 markdown-it-py mammoth nh3 pillow` in a virtual environment and run the same script with `python`. Inputs can be `.md`, `.markdown` or `.docx`. The default output is the same path with `.html`, replaced on re-export. Use `-o path.html` for a different destination.

- Markdown image paths resolve from the source folder. For shared assets outside it, use `--asset-root path/to/project` to allow the relevant project directory. Remote images are left as labeled placeholders. Word images must be embedded.
- The exporter reuses BAKit Mermaid drawings from `BA/diagrams/<anchor>.svg` or `.png` beside the source. Missing drawings retain their code. If diagrams need refreshing, run the BAKit user-flow renderer on a temporary copy, since it edits its input.
- The fixed right sidebar shows constraints above section bookmarks. Constraints come from labeled paragraphs, constraint columns, rule IDs, and sections such as **Constraints**, **Ràng buộc**, **Business Rules** and **Quy tắc nghiệp vụ**. The sidebar links to the original text. On narrow screens the **Sidebar** button opens the right drawer.
- The header switches the document and sidebar between light and dark modes while keeping screenshots in their original colors. The reader follows the system theme by default and remembers a manual choice when local storage is available.

Report the HTML path, image, bookmark and constraint counts, and any warnings. If a count looks wrong, check the source structure and the rendered output before delivery.
