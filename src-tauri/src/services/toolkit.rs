use regex::Regex;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use crate::platform::{copy_path_recursive, normalize_fs_path, safe_remove_path};
use crate::runtimes::AppPaths;

static RE_CATEGORY_OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^<Category_Context[^>]*>\r?\n?"#).unwrap());
static RE_CATEGORY_CLOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^</Category_Context>\r?\n?"#).unwrap());
static RE_INVOKE_SUBAGENT_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)(?:[^\n]*(?:invoke_subagent|`Subagents`)[^\n]*:\r?\n\r?\n)?```\r?\ninvoke_subagent\(Subagents=\[.*?\]\)\r?\n```")
        .unwrap()
});
static RE_EXCESS_BLANKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n{3,}").unwrap());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolkitTransform {
    None,
    ClaudeAgents,
    ClaudeSkills,
    ClaudeRules,
    ClaudeCommands,
    CodexAgents,
    CodexPrompts,
}

impl ToolkitTransform {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim).unwrap_or("") {
            "claude_agents" => Self::ClaudeAgents,
            "claude_skills" => Self::ClaudeSkills,
            "claude_rules" => Self::ClaudeRules,
            "claude_commands" => Self::ClaudeCommands,
            "codex_agents" => Self::CodexAgents,
            "codex_prompts" => Self::CodexPrompts,
            _ => Self::None,
        }
    }
}

pub fn get_default_toolkit_sources(paths: &AppPaths) -> Value {
    json!({
        "bakitPath": paths.toolkits_dir().join("BAKit").to_string_lossy()
    })
}

fn mapped_entry_name(src_path: &Path, transform: ToolkitTransform) -> OsString {
    if transform == ToolkitTransform::CodexAgents && src_path.is_file() {
        let is_md = src_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("md"))
            .unwrap_or(false);
        if is_md {
            if let Some(stem) = src_path.file_stem() {
                let mut name = stem.to_os_string();
                name.push(".toml");
                return name;
            }
        }
    }
    src_path.file_name().unwrap_or_default().to_os_string()
}

fn is_markdown_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("md"))
            .unwrap_or(false)
}

fn split_frontmatter(content: &str) -> (Option<&str>, &str) {
    let rest = if let Some(s) = content.strip_prefix("---\r\n") {
        s
    } else if let Some(s) = content.strip_prefix("---\n") {
        s
    } else {
        return (None, content);
    };

    if let Some(pos) = rest.find("\n---\r\n") {
        let fm = &rest[..pos];
        let body = &rest[pos + 6..];
        (Some(fm), body)
    } else if let Some(pos) = rest.find("\n---\n") {
        let fm = &rest[..pos];
        let body = &rest[pos + 5..];
        (Some(fm), body)
    } else if let Some(fm) = rest.strip_suffix("\n---") {
        (Some(fm), "")
    } else if let Some(fm) = rest.strip_suffix("\n---\r") {
        (Some(fm), "")
    } else if rest == "---" || rest == "---\r" {
        (Some(""), "")
    } else {
        (None, content)
    }
}

fn strip_category_context(body: &str) -> String {
    let no_open = RE_CATEGORY_OPEN.replace_all(body, "");
    let no_close = RE_CATEGORY_CLOSE.replace_all(&no_open, "");
    RE_EXCESS_BLANKS
        .replace_all(no_close.trim(), "\n\n")
        .into_owned()
}

fn unquote_yaml_scalar(raw: &str) -> String {
    let s = raw.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(ch);
            }
        }
        out
    } else if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        s[1..s.len() - 1].replace("''", "'")
    } else {
        s.to_string()
    }
}

fn yaml_double_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[derive(Debug, Default)]
struct ParsedFrontmatter {
    name: Option<String>,
    description: Option<String>,
    model: Option<String>,
    tools: Vec<String>,
    skills: Vec<String>,
}

fn parse_agent_frontmatter(fm: &str) -> ParsedFrontmatter {
    let mut parsed = ParsedFrontmatter::default();
    let mut current_list: Option<&str> = None;

    for raw_line in fm.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(item) = trimmed.strip_prefix("- ") {
            let val = unquote_yaml_scalar(item);
            match current_list {
                Some("tools") => parsed.tools.push(val),
                Some("skills") => parsed.skills.push(val),
                _ => {}
            }
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            if !k.starts_with(' ') && !k.starts_with('\t') {
                let key = k.trim();
                let val = v.trim();
                current_list = None;
                match key {
                    "name" => parsed.name = Some(unquote_yaml_scalar(val)),
                    "description" => parsed.description = Some(unquote_yaml_scalar(val)),
                    "model" => parsed.model = Some(unquote_yaml_scalar(val)),
                    "tools" => {
                        if val.is_empty() {
                            current_list = Some("tools");
                        } else {
                            let inner = val.trim_start_matches('[').trim_end_matches(']');
                            for part in inner.split(',') {
                                let t = unquote_yaml_scalar(part);
                                if !t.is_empty() {
                                    parsed.tools.push(t);
                                }
                            }
                        }
                    }
                    "skills" => {
                        if val.is_empty() {
                            current_list = Some("skills");
                        } else {
                            let inner = val.trim_start_matches('[').trim_end_matches(']');
                            for part in inner.split(',') {
                                let s = unquote_yaml_scalar(part);
                                if !s.is_empty() {
                                    parsed.skills.push(s);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    parsed
}

pub(crate) fn rewrite_claude_paths(text: &str) -> String {
    // Keep `.agents/config/` canonical across all targets.
    text.replace(".agents/skills/", ".claude/skills/")
        .replace(".agents/rules/", ".claude/rules/")
        .replace(".agents/workflows/", ".claude/commands/")
        .replace(".agents/agents/", ".claude/agents/")
}

pub(crate) fn rewrite_claude_tool_refs(text: &str) -> String {
    let claude_parallel_snippet = "\
To run parallel subagents, emit multiple `Agent` tool calls in a single turn:

```
Agent(subagent_type=\"code-scout\", prompt=\"...\")
Agent(subagent_type=\"code-scout\", prompt=\"...\")
```";

    let replaced_block = RE_INVOKE_SUBAGENT_BLOCK.replace_all(text, claude_parallel_snippet);
    replaced_block
        .replace("`invoke_subagent`", "`Agent`")
        .replace("`view_file`", "`Read`")
        .replace("`write_to_file`", "`Write`")
        .replace("`replace_file_content`", "`Edit`")
        .replace("`multi_replace_file_content`", "`Edit`")
        .replace("`list_dir`", "`Glob`")
        .replace("`find_by_name`", "`Glob`")
        .replace("`grep_search`", "`Grep`")
        .replace("`run_command`", "`Bash`")
        .replace("`search_web`", "`WebSearch`")
        .replace("`read_url_content`", "`WebFetch`")
}

pub(crate) fn rewrite_codex_paths_and_refs(text: &str) -> String {
    let codex_parallel_snippet = "\
Dispatch parallel subagents using Codex subagent delegation with the custom agent definitions in `.codex/agents/*.toml` (e.g., spawn 2-3 `code-scout` subagents concurrently and wait for all results before proceeding):

```
code-scout (angle 1)  -> prompt: ...
code-scout (angle 2)  -> prompt: ...
```";

    let replaced_block = RE_INVOKE_SUBAGENT_BLOCK.replace_all(text, codex_parallel_snippet);
    replaced_block
        .replace(".agents/agents/ba-lead.md", ".codex/agents/ba-lead.toml")
        .replace(".agents/agents/", ".codex/agents/")
        .replace(".agents/workflows/", ".codex/prompts/")
        .replace("`invoke_subagent`", "Codex subagent delegation")
}

pub(crate) fn toml_basic_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\u{08}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{0c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub(crate) fn toml_multiline_basic_string(s: &str) -> String {
    let normalized = s.replace("\r\n", "\n").replace('\r', "\n");
    let mut escaped = String::with_capacity(normalized.len() + 16);
    let mut quote_run = 0usize;

    for ch in normalized.chars() {
        if ch == '"' {
            quote_run += 1;
            if quote_run == 3 {
                escaped.push_str("\\\"");
                quote_run = 0;
            } else {
                escaped.push('"');
            }
            continue;
        }
        quote_run = 0;
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push('\n'),
            '\t' => escaped.push('\t'),
            '\u{08}' => escaped.push_str("\\b"),
            '\u{0c}' => escaped.push_str("\\f"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => {
                escaped.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => escaped.push(c),
        }
    }

    // A literal quote immediately before the closing `"""` would make `""""` (invalid TOML).
    if escaped.ends_with('"') {
        escaped.pop();
        escaped.push_str("\\\"");
    }

    format!("\"\"\"\n{escaped}\n\"\"\"")
}

fn map_tool_to_claude(tool: &str) -> Option<&'static str> {
    match tool.trim() {
        "view_file" => Some("Read"),
        "write_to_file" => Some("Write"),
        "replace_file_content" | "multi_replace_file_content" => Some("Edit"),
        "list_dir" | "find_by_name" => Some("Glob"),
        "grep_search" => Some("Grep"),
        "run_command" => Some("Bash"),
        "search_web" => Some("WebSearch"),
        "read_url_content" => Some("WebFetch"),
        "invoke_subagent" => Some("Agent"),
        _ => None,
    }
}

pub fn transform_claude_agent(content: &str) -> String {
    let (fm_opt, raw_body) = split_frontmatter(content);
    let Some(fm) = fm_opt else {
        let body = strip_category_context(raw_body);
        return format!("{}\n", rewrite_claude_tool_refs(&rewrite_claude_paths(&body)));
    };

    let parsed = parse_agent_frontmatter(fm);
    let agent_name = parsed.name.as_deref().unwrap_or("");
    let omit_tools = matches!(agent_name, "figma-analyst" | "competitor-analyst");

    let mut lines = vec!["---".to_string()];
    if let Some(name) = &parsed.name {
        lines.push(format!("name: {name}"));
    }
    if let Some(desc) = &parsed.description {
        let clean_desc = desc.replace("invoke_subagent", "Agent tool");
        lines.push(format!("description: {}", yaml_double_quote(&clean_desc)));
    }
    if let Some(model) = &parsed.model {
        lines.push(format!("model: {model}"));
    }

    if !omit_tools && !parsed.tools.is_empty() {
        let mut mapped: Vec<&'static str> = Vec::new();
        for t in &parsed.tools {
            if let Some(ct) = map_tool_to_claude(t) {
                if !mapped.contains(&ct) {
                    mapped.push(ct);
                }
            }
        }
        if !mapped.is_empty() {
            lines.push("tools:".to_string());
            for t in mapped {
                lines.push(format!("  - {t}"));
            }
        }
    }

    if !parsed.skills.is_empty() {
        lines.push("skills:".to_string());
        for s in &parsed.skills {
            lines.push(format!("  - {s}"));
        }
    }
    lines.push("---".to_string());

    let body = strip_category_context(raw_body);
    let rewritten = rewrite_claude_tool_refs(&rewrite_claude_paths(&body));
    format!("{}\n\n{}\n", lines.join("\n"), rewritten.trim())
}

pub fn transform_claude_rule(content: &str) -> String {
    let (_fm, raw_body) = split_frontmatter(content);
    let rewritten = rewrite_claude_paths(raw_body.trim());
    format!("{rewritten}\n")
}

pub fn transform_claude_command(content: &str) -> String {
    let (fm_opt, raw_body) = split_frontmatter(content);
    let rewritten = rewrite_claude_tool_refs(&rewrite_claude_paths(raw_body.trim()));
    if let Some(fm) = fm_opt {
        format!("---\n{}\n---\n\n{}\n", fm.trim(), rewritten)
    } else {
        format!("{rewritten}\n")
    }
}

pub fn transform_codex_agent(content: &str, fallback_name: &str) -> String {
    let (fm_opt, raw_body) = split_frontmatter(content);
    let parsed = fm_opt.map(parse_agent_frontmatter).unwrap_or_default();

    let name = parsed
        .name
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_name.to_string());
    let description = parsed
        .description
        .unwrap_or_default()
        .replace("invoke_subagent", "Codex subagents");

    let body = strip_category_context(raw_body);
    let mut instructions = rewrite_codex_paths_and_refs(&body);
    if !parsed.skills.is_empty() {
        let skill_line = format!(
            "Skills (under .agents/skills/): {}",
            parsed.skills.join(", ")
        );
        instructions = format!("{skill_line}\n\n{}", instructions.trim());
    } else {
        instructions = instructions.trim().to_string();
    }

    format!(
        "name = {}\ndescription = {}\ndeveloper_instructions = {}\n",
        toml_basic_string(&name),
        toml_basic_string(&description),
        toml_multiline_basic_string(&instructions)
    )
}

pub fn transform_codex_prompt(content: &str) -> String {
    let (fm_opt, raw_body) = split_frontmatter(content);
    let rewritten = rewrite_codex_paths_and_refs(raw_body.trim());
    if let Some(fm) = fm_opt {
        format!("---\n{}\n---\n\n{}\n", fm.trim(), rewritten)
    } else {
        format!("{rewritten}\n")
    }
}

fn copy_transformed_file(
    src: &Path,
    dest: &Path,
    transform: ToolkitTransform,
) -> Result<(), String> {
    if !is_markdown_file(src) {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::copy(src, dest).map_err(|e| e.to_string())?;
        return Ok(());
    }

    let raw = match fs::read_to_string(src) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|err| err.to_string())?;
            }
            fs::copy(src, dest).map_err(|err| err.to_string())?;
            return Ok(());
        }
        Err(e) => return Err(e.to_string()),
    };
    let transformed = match transform {
        ToolkitTransform::None => raw,
        ToolkitTransform::ClaudeAgents => transform_claude_agent(&raw),
        ToolkitTransform::ClaudeSkills => rewrite_claude_paths(&raw),
        ToolkitTransform::ClaudeRules => transform_claude_rule(&raw),
        ToolkitTransform::ClaudeCommands => transform_claude_command(&raw),
        ToolkitTransform::CodexAgents => {
            let fallback = src
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("agent");
            transform_codex_agent(&raw, fallback)
        }
        ToolkitTransform::CodexPrompts => transform_codex_prompt(&raw),
    };

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(dest, transformed).map_err(|e| e.to_string())
}

fn copy_transformed_recursive(
    src: &Path,
    dest: &Path,
    transform: ToolkitTransform,
) -> Result<(), String> {
    if src.is_dir() {
        fs::create_dir_all(dest).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let child_src = entry.path();
            let child_name = mapped_entry_name(&child_src, transform);
            let child_dest = dest.join(child_name);
            copy_transformed_recursive(&child_src, &child_dest, transform)?;
        }
        Ok(())
    } else {
        copy_transformed_file(src, dest, transform)
    }
}

pub fn check_toolkit_status(
    project_path: &str,
    name: &str,
    source_path: Option<&str>,
    transform: Option<&str>,
) -> Value {
    let tf = ToolkitTransform::parse(transform);
    let target_path = normalize_fs_path(project_path).join(name);
    if let Some(src) = source_path.filter(|s| !s.is_empty()) {
        let src_p = normalize_fs_path(src);
        if src_p.exists() {
            if src_p.is_dir() {
                if !target_path.exists() {
                    return json!({ "exists": false });
                }
                let Ok(entries) = fs::read_dir(&src_p) else {
                    return json!({ "exists": false });
                };
                let items: Vec<_> = entries.flatten().collect();
                if items.is_empty() {
                    return json!({ "exists": target_path.exists() });
                }
                for item in items {
                    let mapped = mapped_entry_name(&item.path(), tf);
                    if !target_path.join(mapped).exists() {
                        return json!({ "exists": false });
                    }
                }
                return json!({ "exists": true });
            }
            return json!({ "exists": target_path.exists() });
        }
    }
    json!({ "exists": target_path.exists() })
}

pub fn deploy_toolkit(
    project_path: &str,
    name: &str,
    source_path: &str,
    preserve_existing: bool,
    transform: Option<&str>,
) -> Value {
    let tf = ToolkitTransform::parse(transform);
    let src_p = normalize_fs_path(source_path);
    let dest_p = normalize_fs_path(project_path).join(name);

    if !src_p.exists() {
        return json!({
            "success": false,
            "error": format!("Source path does not exist: {source_path}")
        });
    }

    let result: Result<(), String> = (|| {
        if src_p.is_dir() {
            fs::create_dir_all(&dest_p).map_err(|e| e.to_string())?;
            for entry in fs::read_dir(&src_p).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let item_src = entry.path();
                let item_name = mapped_entry_name(&item_src, tf);
                let item_dest = dest_p.join(item_name);
                if item_dest.exists() {
                    if preserve_existing {
                        continue;
                    }
                    safe_remove_path(&item_dest)?;
                }
                if tf == ToolkitTransform::None {
                    copy_path_recursive(&item_src, &item_dest)?;
                } else {
                    copy_transformed_recursive(&item_src, &item_dest, tf)?;
                }
            }
        } else {
            if let Some(parent) = dest_p.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            if dest_p.exists() {
                safe_remove_path(&dest_p)?;
            }
            if tf == ToolkitTransform::None {
                fs::copy(&src_p, &dest_p).map_err(|e| e.to_string())?;
            } else {
                copy_transformed_file(&src_p, &dest_p, tf)?;
            }
        }
        Ok(())
    })();

    match result {
        Ok(()) => json!({ "success": true }),
        Err(err) => json!({ "success": false, "error": err }),
    }
}

fn cleanup_empty_dir(dir: &Path) {
    if let Ok(mut rem) = fs::read_dir(dir) {
        if rem.next().is_none() {
            let _ = safe_remove_path(dir);
        }
    }
}

pub fn remove_toolkit(
    project_path: &str,
    name: &str,
    source_path: Option<&str>,
    transform: Option<&str>,
) -> Value {
    let tf = ToolkitTransform::parse(transform);
    let project_p = normalize_fs_path(project_path);
    let dest_p = project_p.join(name);
    let result: Result<(), String> = (|| {
        if let Some(src) = source_path.filter(|s| !s.is_empty()) {
            let src_p = normalize_fs_path(src);
            if src_p.exists() && src_p.is_dir() {
                if dest_p.exists() {
                    for entry in fs::read_dir(&src_p).map_err(|e| e.to_string())? {
                        let entry = entry.map_err(|e| e.to_string())?;
                        let item_name = mapped_entry_name(&entry.path(), tf);
                        let item_dest = dest_p.join(item_name);
                        if item_dest.exists() {
                            safe_remove_path(&item_dest)?;
                        }
                    }
                    cleanup_empty_dir(&dest_p);
                    if let Some(parent) = dest_p.parent() {
                        if parent != project_p {
                            let is_tool_root = parent
                                .file_name()
                                .and_then(|n| n.to_str())
                                .map(|n| n == ".claude" || n == ".codex")
                                .unwrap_or(false);
                            if is_tool_root {
                                cleanup_empty_dir(parent);
                            }
                        }
                    }
                }
                return Ok(());
            }
        }
        if dest_p.exists() {
            safe_remove_path(&dest_p)?;
            if let Some(parent) = dest_p.parent() {
                if parent != project_p {
                    let is_tool_root = parent
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n == ".claude" || n == ".codex")
                        .unwrap_or(false);
                    if is_tool_root {
                        cleanup_empty_dir(parent);
                    }
                }
            }
        }
        Ok(())
    })();

    match result {
        Ok(()) => json!({ "success": true }),
        Err(err) => json!({ "success": false, "error": err }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static TEST_COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn make_temp_dir(label: &str) -> PathBuf {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ba_space_toolkit_test_{}_{}_{}",
            std::process::id(),
            label,
            id
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn bakit_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("toolkits")
            .join("BAKit")
    }

    #[test]
    fn deploys_all_real_bakit_agents_for_claude_code() {
        let project = make_temp_dir("claude_agents");
        let agents_src = bakit_dir().join("agents");
        let src_str = agents_src.to_string_lossy();
        let proj_str = project.to_string_lossy();

        let res = deploy_toolkit(&proj_str, ".claude/agents", &src_str, false, Some("claude_agents"));
        assert_eq!(res["success"], true);

        let status = check_toolkit_status(&proj_str, ".claude/agents", Some(&src_str), Some("claude_agents"));
        assert_eq!(status["exists"], true);

        // Put a custom user agent that must survive removal.
        let custom_path = project.join(".claude/agents/my-custom.md");
        fs::write(&custom_path, "---\nname: my-custom\n---\nUser agent\n").unwrap();

        let expected_agents = [
            "ba-lead",
            "ba-brainstormer",
            "ba-researcher",
            "ba-spec-writer",
            "code-scout",
            "competitor-analyst",
            "evidence-verifier",
            "figma-analyst",
        ];

        for name in expected_agents {
            let content = fs::read_to_string(project.join(format!(".claude/agents/{name}.md"))).unwrap();
            let (fm_opt, body) = split_frontmatter(&content);
            let fm = fm_opt.unwrap_or_else(|| panic!("{name} missing frontmatter"));
            assert!(fm.contains(&format!("name: {name}")), "{name} missing name");
            assert!(fm.contains("description: "), "{name} missing description");
            assert!(fm.contains("model: inherit"), "{name} missing model");
            assert!(fm.contains("skills:"), "{name} missing skills");
            assert!(!fm.contains("mainAgent:"), "{name} leaked mainAgent");
            assert!(!fm.contains("subagent:"), "{name} leaked subagent");
            assert!(!body.contains("<Category_Context"), "{name} leaked Category_Context open");
            assert!(!body.contains("</Category_Context>"), "{name} leaked Category_Context close");
            assert!(!body.contains(".agents/skills/"), "{name} leaked .agents/skills/");
            assert!(!body.contains(".agents/rules/"), "{name} leaked .agents/rules/");
            assert!(!body.contains(".agents/workflows/"), "{name} leaked .agents/workflows/");
            assert!(!body.contains(".agents/agents/"), "{name} leaked .agents/agents/");
            assert!(!body.contains("`invoke_subagent`"), "{name} leaked invoke_subagent");

            // MCP-enabled analysts must omit `tools:` so Claude Code does not block MCP tools.
            if matches!(name, "figma-analyst" | "competitor-analyst") {
                assert!(!fm.contains("\ntools:"), "{name} must omit tools allowlist for MCP");
            } else {
                assert!(fm.contains("\ntools:"), "{name} should have mapped tools allowlist");
            }
        }

        let ba_lead = fs::read_to_string(project.join(".claude/agents/ba-lead.md")).unwrap();
        assert!(ba_lead.contains("  - Agent"));
        assert!(ba_lead.contains("  - Read"));
        assert!(ba_lead.contains("  - Write"));
        assert!(ba_lead.contains("  - Edit"));
        assert!(ba_lead.contains("  - Glob"));
        assert!(ba_lead.contains("  - Grep"));
        assert!(ba_lead.contains("Agent(subagent_type=\"code-scout\""));
        assert!(!ba_lead.contains("invoke_subagent"));

        let researcher = fs::read_to_string(project.join(".claude/agents/ba-researcher.md")).unwrap();
        assert!(researcher.contains("  - WebFetch"));
        assert!(researcher.contains("  - WebSearch"));
        assert!(researcher.contains("  - Bash"));

        let rm = remove_toolkit(&proj_str, ".claude/agents", Some(&src_str), Some("claude_agents"));
        assert_eq!(rm["success"], true);
        assert!(custom_path.exists());
        assert!(!project.join(".claude/agents/ba-lead.md").exists());

        let _ = fs::remove_dir_all(&project);
    }

    #[test]
    fn deploys_claude_skills_rules_and_commands_keeping_shared_config() {
        let project = make_temp_dir("claude_misc");
        let root = bakit_dir();
        let proj_str = project.to_string_lossy();

        // Skills: rewrites .agents/{skills,rules,workflows,agents}/ while keeping .agents/config/
        let skills_src = root.join("skills");
        let skills_str = skills_src.to_string_lossy();
        let res = deploy_toolkit(&proj_str, ".claude/skills", &skills_str, false, Some("claude_skills"));
        assert_eq!(res["success"], true);
        let checklist_skill = fs::read_to_string(project.join(".claude/skills/ba-checklist/SKILL.md")).unwrap();
        assert!(checklist_skill.contains(".agents/config/ba-project-config.md"));
        assert!(checklist_skill.contains(".claude/skills/ba-templates/templates/feature-checklist.md"));
        assert!(!checklist_skill.contains(".agents/skills/"));
        // Non-md script preserved verbatim
        assert!(project.join(".claude/skills/apk-code-index/scripts/apk_index.py").exists());

        // Rules: strips trigger: always_on
        let rules_src = root.join("rules");
        let rules_str = rules_src.to_string_lossy();
        let res = deploy_toolkit(&proj_str, ".claude/rules", &rules_str, false, Some("claude_rules"));
        assert_eq!(res["success"], true);
        let global_rule = fs::read_to_string(project.join(".claude/rules/ba-global-rules.md")).unwrap();
        assert!(!global_rule.contains("trigger: always_on"));
        assert!(global_rule.contains(".agents/config/ba-project-config.md"));

        // Commands: keeps description frontmatter, rewrites paths/tools
        let workflows_src = root.join("workflows");
        let workflows_str = workflows_src.to_string_lossy();
        let res = deploy_toolkit(&proj_str, ".claude/commands", &workflows_str, false, Some("claude_commands"));
        assert_eq!(res["success"], true);
        let figma_cmd = fs::read_to_string(project.join(".claude/commands/ba-figma.md")).unwrap();
        assert!(figma_cmd.starts_with("---\ndescription:"));
        assert!(figma_cmd.contains(".claude/agents/ba-lead.md"));
        assert!(figma_cmd.contains("`Agent`"));
        assert!(figma_cmd.contains("`Read`"));
        assert!(figma_cmd.contains(".agents/config/ba-project-config.md"));

        // Check statuses
        assert_eq!(
            check_toolkit_status(&proj_str, ".claude/skills", Some(&skills_str), Some("claude_skills"))["exists"],
            true
        );
        assert_eq!(
            check_toolkit_status(&proj_str, ".claude/rules", Some(&rules_str), Some("claude_rules"))["exists"],
            true
        );
        assert_eq!(
            check_toolkit_status(&proj_str, ".claude/commands", Some(&workflows_str), Some("claude_commands"))["exists"],
            true
        );

        // Remove all and verify .claude dir cleaned up completely
        assert_eq!(remove_toolkit(&proj_str, ".claude/skills", Some(&skills_str), Some("claude_skills"))["success"], true);
        assert_eq!(remove_toolkit(&proj_str, ".claude/rules", Some(&rules_str), Some("claude_rules"))["success"], true);
        assert_eq!(remove_toolkit(&proj_str, ".claude/commands", Some(&workflows_str), Some("claude_commands"))["success"], true);
        assert!(!project.join(".claude").exists());

        let _ = fs::remove_dir_all(&project);
    }

    #[test]
    fn deploys_and_removes_all_real_bakit_agents_as_codex_toml() {
        let project = make_temp_dir("codex_agents");
        let agents_src = bakit_dir().join("agents");
        let src_str = agents_src.to_string_lossy();
        let proj_str = project.to_string_lossy();

        let res = deploy_toolkit(&proj_str, ".codex/agents", &src_str, false, Some("codex_agents"));
        assert_eq!(res["success"], true);
        assert_eq!(
            check_toolkit_status(&proj_str, ".codex/agents", Some(&src_str), Some("codex_agents"))["exists"],
            true
        );

        let user_toml = project.join(".codex/agents/user-helper.toml");
        fs::write(&user_toml, "name = \"user-helper\"\n").unwrap();

        for entry in fs::read_dir(&agents_src).unwrap().flatten() {
            let stem = entry.path().file_stem().unwrap().to_string_lossy().into_owned();
            let toml_path = project.join(format!(".codex/agents/{stem}.toml"));
            assert!(toml_path.exists(), "Missing {stem}.toml");
            assert!(!project.join(format!(".codex/agents/{stem}.md")).exists());

            let raw = fs::read_to_string(&toml_path).unwrap();
            assert!(raw.starts_with(&format!("name = \"{stem}\"\n")));
            assert!(raw.contains("\ndescription = \""));
            assert!(raw.contains("\ndeveloper_instructions = \"\"\"\n"));
            assert!(raw.ends_with("\n\"\"\"\n"));
            assert!(!raw.ends_with("\"\"\"\"\n"));

            let inner = raw
                .split_once("developer_instructions = \"\"\"\n")
                .unwrap()
                .1
                .strip_suffix("\n\"\"\"\n")
                .unwrap();
            assert!(!inner.contains("\"\"\""), "{stem}.toml has unescaped triple quotes");
            assert!(!inner.contains("<Category_Context"), "{stem}.toml leaked Category_Context");
            assert!(inner.contains("Skills (under .agents/skills/):"), "{stem}.toml missing skills header");
        }

        // Remove leaves user TOML intact
        assert_eq!(
            remove_toolkit(&proj_str, ".codex/agents", Some(&src_str), Some("codex_agents"))["success"],
            true
        );
        assert!(user_toml.exists());
        assert!(!project.join(".codex/agents/ba-lead.toml").exists());

        // Remove user TOML and test empty cleanup with codex_prompts
        fs::remove_file(&user_toml).unwrap();
        let workflows_src = bakit_dir().join("workflows");
        let wf_str = workflows_src.to_string_lossy();
        assert_eq!(
            deploy_toolkit(&proj_str, ".codex/prompts", &wf_str, false, Some("codex_prompts"))["success"],
            true
        );
        let figma_prompt = fs::read_to_string(project.join(".codex/prompts/ba-figma.md")).unwrap();
        assert!(figma_prompt.contains(".codex/agents/ba-lead.toml"));
        assert!(figma_prompt.contains("Codex subagent delegation"));
        assert_eq!(
            check_toolkit_status(&proj_str, ".codex/prompts", Some(&wf_str), Some("codex_prompts"))["exists"],
            true
        );
        assert_eq!(
            remove_toolkit(&proj_str, ".codex/prompts", Some(&wf_str), Some("codex_prompts"))["success"],
            true
        );
        assert!(!project.join(".codex/prompts").exists());
        // .codex/agents still had nothing left, remove_toolkit cleans parent if empty when removing it
        assert_eq!(
            remove_toolkit(&proj_str, ".codex/agents", Some(&src_str), Some("codex_agents"))["success"],
            true
        );
        assert!(!project.join(".codex").exists());

        let _ = fs::remove_dir_all(&project);
    }

    #[test]
    fn toml_escaping_handles_windows_paths_and_quotes() {
        assert_eq!(
            toml_basic_string(r#"C:\Users\Peter\"quoted""#),
            r#""C:\\Users\\Peter\\\"quoted\"""#
        );
        let multi = toml_multiline_basic_string("path C:\\a\\b\nend \"\"\" and \"");
        assert!(multi.starts_with("\"\"\"\n"));
        assert!(multi.ends_with("\n\"\"\""));
        assert!(!multi.ends_with("\"\"\"\""));
        assert!(multi.contains("C:\\\\a\\\\b"));
        let inner = &multi[4..multi.len() - 4];
        assert!(!inner.contains("\"\"\""));
    }
}
