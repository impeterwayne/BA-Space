use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use crate::platform::{home_dir, is_any_os_absolute, normalize_fs_path, safe_remove_path};
use crate::runtimes::{AppPaths, NpxLaunch};
use crate::services::toolkit::{
    rewrite_claude_paths, rewrite_claude_tool_refs, rewrite_codex_paths_and_refs, toml_basic_string,
};

pub const MOBILERUN_SERVER_NAME: &str = "mobilerun";
pub const MOBILERUN_PACKAGE: &str = "@impeterwayne/mobilerun-mcp@latest";
pub const FIGMA_SERVER_NAME: &str = "figma-mcp-android";
pub const FIGMA_PACKAGE: &str = "@impeterwayne/figma-mcp-android@latest";

const AGENTS_MD_START: &str = "<!-- bakit:orchestrate:start -->";
const AGENTS_MD_END: &str = "<!-- bakit:orchestrate:end -->";

static RE_AGENTS_MD_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<!-- bakit:orchestrate:start -->[\s\S]*?<!-- bakit:orchestrate:end -->\r?\n?")
        .unwrap()
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolkitTarget {
    Antigravity,
    Claude,
    Codex,
}

impl ToolkitTarget {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim).unwrap_or("").to_ascii_lowercase().as_str() {
            "claude" | "claude-code" | "claudecode" => Self::Claude,
            "codex" => Self::Codex,
            _ => Self::Antigravity,
        }
    }

    pub fn instructions_filename(self) -> &'static str {
        match self {
            Self::Claude => "CLAUDE.md",
            Self::Antigravity | Self::Codex => "AGENTS.md",
        }
    }
}

pub fn get_antigravity_mcp_config_path() -> PathBuf {
    let gemini_dir = home_dir().join(".gemini");
    let current_dir = gemini_dir.join("config");
    if current_dir.exists() {
        current_dir.join("mcp_config.json")
    } else {
        gemini_dir.join("antigravity").join("mcp_config.json")
    }
}

pub fn get_claude_global_mcp_config_path() -> PathBuf {
    home_dir().join(".claude.json")
}

pub fn get_codex_global_config_path() -> PathBuf {
    if let Ok(codex_home) = std::env::var("CODEX_HOME") {
        let trimmed = codex_home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("config.toml");
        }
    }
    home_dir().join(".codex").join("config.toml")
}

fn workspace_antigravity_plugin_dir(project_path: &str, plugin_name: &str) -> PathBuf {
    normalize_fs_path(project_path)
        .join(".agents")
        .join("plugins")
        .join(plugin_name)
}

fn workspace_mobilerun_config_path(project_path: &str, target: ToolkitTarget) -> PathBuf {
    match target {
        ToolkitTarget::Antigravity => workspace_antigravity_plugin_dir(project_path, "mobilerun")
            .join("mcp_config.json"),
        ToolkitTarget::Claude => normalize_fs_path(project_path).join(".mcp.json"),
        ToolkitTarget::Codex => normalize_fs_path(project_path)
            .join(".codex")
            .join("config.toml"),
    }
}

fn workspace_figma_config_path(project_path: &str, target: ToolkitTarget) -> PathBuf {
    match target {
        ToolkitTarget::Antigravity => workspace_antigravity_plugin_dir(project_path, "figma")
            .join("mcp_config.json"),
        ToolkitTarget::Claude => normalize_fs_path(project_path).join(".mcp.json"),
        ToolkitTarget::Codex => normalize_fs_path(project_path)
            .join(".codex")
            .join("config.toml"),
    }
}

fn read_mcp_config(config_path: &Path) -> Result<Value, String> {
    if !config_path.exists() {
        return Ok(json!({ "mcpServers": {} }));
    }
    let raw = fs::read_to_string(config_path).map_err(|e| e.to_string())?;
    let stripped = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    if stripped.trim().is_empty() {
        return Ok(json!({ "mcpServers": {} }));
    }
    let mut cfg: Value = serde_json::from_str(stripped).map_err(|e| e.to_string())?;
    if !cfg.get("mcpServers").map(|v| v.is_object()).unwrap_or(false) {
        cfg["mcpServers"] = Value::Object(Map::new());
    }
    Ok(cfg)
}

fn write_mcp_config(config_path: &Path, cfg: &Value) -> Result<(), String> {
    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if config_path.exists() {
        let bak = PathBuf::from(format!("{}.bak", config_path.display()));
        let _ = fs::copy(config_path, bak);
    }
    let text = format!(
        "{}\n",
        serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?
    );
    fs::write(config_path, text).map_err(|e| e.to_string())
}

fn write_text_with_backup(config_path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if config_path.exists() {
        let bak = PathBuf::from(format!("{}.bak", config_path.display()));
        let _ = fs::copy(config_path, bak);
    }
    fs::write(config_path, content).map_err(|e| e.to_string())
}

fn npx_server_entry(paths: &AppPaths, existing: Option<&Value>, pkg: &str) -> Value {
    let launch = paths.npx_launch(&["-y", pkg]);
    let mut obj = existing
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    obj.insert("command".into(), Value::String(launch.command));
    obj.insert(
        "args".into(),
        Value::Array(launch.args.into_iter().map(Value::String).collect()),
    );
    if let Some(launch_env) = launch.env {
        let mut env_obj = obj
            .get("env")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        for (k, v) in launch_env {
            env_obj.insert(k, Value::String(v));
        }
        obj.insert("env".into(), Value::Object(env_obj));
    }
    Value::Object(obj)
}

fn claude_npx_server_entry(paths: &AppPaths, existing: Option<&Value>, pkg: &str) -> Value {
    let mut entry = npx_server_entry(paths, existing, pkg);
    if let Some(obj) = entry.as_object_mut() {
        obj.insert("type".into(), Value::String("stdio".into()));
    }
    entry
}

fn is_stale_files(files: Vec<String>) -> bool {
    files
        .into_iter()
        .any(|f| is_any_os_absolute(&f) && !Path::new(&f).exists())
}

fn is_stale_entry(entry: &Value) -> bool {
    let Some(command) = entry.get("command").and_then(|v| v.as_str()) else {
        return false;
    };
    let mut files = vec![command.to_string()];
    if let Some(args) = entry.get("args").and_then(|v| v.as_array()) {
        for a in args {
            if let Some(s) = a.as_str() {
                if s.ends_with("npx-cli.js") {
                    files.push(s.to_string());
                }
            }
        }
    }
    is_stale_files(files)
}

fn repair_server_entry(
    paths: &AppPaths,
    config_path: &Path,
    server_name: &str,
    pkg: &str,
    is_claude: bool,
) -> Result<bool, String> {
    let mut cfg = read_mcp_config(config_path)?;
    let Some(entry) = cfg
        .get("mcpServers")
        .and_then(|m| m.get(server_name))
        .cloned()
    else {
        return Ok(false);
    };
    if is_stale_entry(&entry) {
        let repaired = if is_claude {
            claude_npx_server_entry(paths, Some(&entry), pkg)
        } else {
            npx_server_entry(paths, Some(&entry), pkg)
        };
        cfg["mcpServers"][server_name] = repaired;
        write_mcp_config(config_path, &cfg)?;
    }
    Ok(true)
}

fn entry_is_figma_enabled(name: &str, entry: &Value) -> bool {
    if entry.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false) {
        return false;
    }
    let cmd = entry.get("command").and_then(|v| v.as_str()).unwrap_or("");
    let args = entry
        .get("args")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    let combined = format!("{cmd} {args}");
    name == FIGMA_SERVER_NAME || combined.contains("figma-mcp-android")
}

fn find_global_figma_in_json(config_path: &Path) -> Option<PathBuf> {
    let cfg = read_mcp_config(config_path).ok()?;
    let servers = cfg.get("mcpServers")?.as_object()?;
    let found = servers
        .iter()
        .any(|(name, entry)| entry_is_figma_enabled(name, entry));
    found.then(|| config_path.to_path_buf())
}

fn is_globally_registered_mobilerun_in_json(global_config_path: &Path) -> bool {
    read_mcp_config(global_config_path)
        .ok()
        .and_then(|cfg| cfg.get("mcpServers")?.get(MOBILERUN_SERVER_NAME).cloned())
        .is_some()
}

// ── Section-aware Codex TOML helpers ─────────────────────────────────

fn parse_toml_header(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    if trimmed.starts_with("[[") || !trimmed.starts_with('[') {
        return None;
    }
    // Strip closing bracket ignoring trailing comment
    let rest = &trimmed[1..];
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in rest.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => in_double = true,
            '\'' => in_single = true,
            ']' => return Some(rest[..idx].trim()),
            _ => {}
        }
    }
    None
}

fn strip_toml_quotes(segment: &str) -> String {
    let s = segment.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        toml_unescape_basic(&s[1..s.len() - 1])
    } else if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn split_toml_key_path(header: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for ch in header.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if in_double {
            current.push(ch);
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            current.push(ch);
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_double = true;
                current.push(ch);
            }
            '\'' => {
                in_single = true;
                current.push(ch);
            }
            '.' => {
                parts.push(strip_toml_quotes(&current));
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        parts.push(strip_toml_quotes(&current));
    }
    parts
}

fn toml_header_matches_server(header: &str, server_name: &str, include_subtables: bool) -> bool {
    let parts = split_toml_key_path(header);
    if parts.len() < 2 || parts[0] != "mcp_servers" || parts[1] != server_name {
        return false;
    }
    include_subtables || parts.len() == 2
}

fn toml_header_server_name(header: &str) -> Option<(String, bool)> {
    let parts = split_toml_key_path(header);
    if parts.len() >= 2 && parts[0] == "mcp_servers" {
        Some((parts[1].clone(), parts.len() == 2))
    } else {
        None
    }
}

fn toml_format_key(key: &str) -> String {
    if !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        key.to_string()
    } else {
        toml_basic_string(key)
    }
}

fn toml_unescape_basic(inner: &str) -> String {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('b') => out.push('\u{08}'),
                Some('f') => out.push('\u{0c}'),
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                        if let Some(c) = char::from_u32(code) {
                            out.push(c);
                            continue;
                        }
                    }
                    out.push_str("\\u");
                    out.push_str(&hex);
                }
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
}

fn parse_toml_string_literal(raw: &str) -> Option<String> {
    let s = raw.trim();
    if let Some(rest) = s.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('\\') => out.push('\\'),
                    Some('"') => out.push('"'),
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('b') => out.push('\u{08}'),
                    Some('f') => out.push('\u{0c}'),
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        if let Ok(code) = u32::from_str_radix(&hex, 16) {
                            if let Some(c) = char::from_u32(code) {
                                out.push(c);
                                continue;
                            }
                        }
                        out.push_str("\\u");
                        out.push_str(&hex);
                    }
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => break,
                }
            } else if ch == '"' {
                return Some(out);
            } else {
                out.push(ch);
            }
        }
        None
    } else if let Some(rest) = s.strip_prefix('\'') {
        let end = rest.find('\'')?;
        Some(rest[..end].to_string())
    } else {
        None
    }
}

fn parse_toml_string_array(raw: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut chars = raw.chars().peekable();
    while let Some(&ch) = chars.peek() {
        match ch {
            '"' => {
                chars.next();
                let mut lit = String::new();
                while let Some(c) = chars.next() {
                    if c == '\\' {
                        lit.push('\\');
                        if let Some(next_c) = chars.next() {
                            lit.push(next_c);
                        }
                    } else if c == '"' {
                        break;
                    } else {
                        lit.push(c);
                    }
                }
                items.push(toml_unescape_basic(&lit));
            }
            '\'' => {
                chars.next();
                let mut lit = String::new();
                while let Some(c) = chars.next() {
                    if c == '\'' {
                        break;
                    }
                    lit.push(c);
                }
                items.push(lit);
            }
            '#' => {
                // Skip comment until newline
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            ']' => break,
            _ => {
                chars.next();
            }
        }
    }
    items
}

fn strip_toml_inline_comment(val: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in val.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => in_double = true,
            '\'' => in_single = true,
            '#' => return val[..idx].trim(),
            _ => {}
        }
    }
    val.trim()
}

fn parse_toml_kv(line: &str) -> Option<(String, &str)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
        return None;
    }
    let (k, v) = trimmed.split_once('=')?;
    Some((strip_toml_quotes(k), v.trim()))
}

fn codex_toml_collect_sections(content: &str) -> Vec<(String, String)> {
    let mut sections: Vec<(String, String)> = Vec::new();
    let mut current_header = String::new();
    let mut current_body = String::new();

    for line in content.split_inclusive('\n') {
        if let Some(header) = parse_toml_header(line) {
            if !current_header.is_empty() {
                sections.push((current_header, current_body));
                current_body = String::new();
            }
            current_header = header.to_string();
            continue;
        }
        if !current_header.is_empty() {
            current_body.push_str(line);
        }
    }
    if !current_header.is_empty() {
        sections.push((current_header, current_body));
    }
    sections
}

fn extract_toml_command_and_args(body: &str) -> (Option<String>, Vec<String>, bool) {
    let mut command: Option<String> = None;
    let mut args: Vec<String> = Vec::new();
    let mut disabled = false;

    let lines: Vec<&str> = body.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        if let Some((key, val)) = parse_toml_kv(lines[i]) {
            match key.as_str() {
                "command" => {
                    command = parse_toml_string_literal(val);
                }
                "args" => {
                    let mut buf = val.to_string();
                    while !buf.contains(']') && i + 1 < lines.len() {
                        i += 1;
                        buf.push('\n');
                        buf.push_str(lines[i]);
                    }
                    args = parse_toml_string_array(&buf);
                }
                "enabled" => {
                    if strip_toml_inline_comment(val) == "false" {
                        disabled = true;
                    }
                }
                "disabled" => {
                    if strip_toml_inline_comment(val) == "true" {
                        disabled = true;
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    (command, args, disabled)
}

fn codex_toml_has_server(content: &str, server_name: &str) -> bool {
    for (header, body) in codex_toml_collect_sections(content) {
        if toml_header_matches_server(&header, server_name, false) {
            let (_cmd, _args, disabled) = extract_toml_command_and_args(&body);
            return !disabled;
        }
    }
    false
}

fn codex_toml_find_figma(content: &str) -> bool {
    for (header, body) in codex_toml_collect_sections(content) {
        if let Some((name, true)) = toml_header_server_name(&header) {
            let (cmd, args, disabled) = extract_toml_command_and_args(&body);
            if disabled {
                continue;
            }
            let combined = format!("{} {}", cmd.unwrap_or_default(), args.join(" "));
            if name == FIGMA_SERVER_NAME || combined.contains("figma-mcp-android") {
                return true;
            }
        }
    }
    false
}

fn codex_toml_is_stale_server(content: &str, server_name: &str) -> bool {
    for (header, body) in codex_toml_collect_sections(content) {
        if toml_header_matches_server(&header, server_name, false) {
            let (cmd, args, _disabled) = extract_toml_command_and_args(&body);
            let Some(command) = cmd else {
                return false;
            };
            let mut files = vec![command];
            for a in args {
                if a.ends_with("npx-cli.js") {
                    files.push(a);
                }
            }
            return is_stale_files(files);
        }
    }
    false
}

fn codex_toml_extract_server_env(content: &str, server_name: &str) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    for (header, body) in codex_toml_collect_sections(content) {
        let parts = split_toml_key_path(&header);
        if parts.len() == 3
            && parts[0] == "mcp_servers"
            && parts[1] == server_name
            && parts[2] == "env"
        {
            for line in body.lines() {
                if let Some((k, v)) = parse_toml_kv(line) {
                    if let Some(parsed_v) = parse_toml_string_literal(v) {
                        env.insert(k, parsed_v);
                    }
                }
            }
        }
    }
    env
}

fn codex_toml_remove_server(content: &str, server_name: &str) -> (String, bool) {
    let mut out = String::with_capacity(content.len());
    let mut skipping = false;
    let mut removed = false;

    for line in content.split_inclusive('\n') {
        if let Some(header) = parse_toml_header(line) {
            if toml_header_matches_server(header, server_name, true) {
                skipping = true;
                removed = true;
                continue;
            }
            skipping = false;
        }
        if !skipping {
            out.push_str(line);
        }
    }

    if removed {
        let cleaned = out.trim_end().to_string();
        if cleaned.is_empty() {
            (String::new(), true)
        } else {
            (format!("{cleaned}\n"), true)
        }
    } else {
        (content.to_string(), false)
    }
}

fn codex_toml_upsert_server(content: &str, server_name: &str, launch: &NpxLaunch) -> String {
    let mut merged_env = codex_toml_extract_server_env(content, server_name);
    if let Some(launch_env) = &launch.env {
        for (k, v) in launch_env {
            merged_env.insert(k.clone(), v.clone());
        }
    }

    let (stripped, _) = codex_toml_remove_server(content, server_name);
    let base = stripped.trim_end();

    let key = toml_format_key(server_name);
    let args_toml = launch
        .args
        .iter()
        .map(|a| toml_basic_string(a))
        .collect::<Vec<_>>()
        .join(", ");

    let mut block = format!(
        "[mcp_servers.{key}]\ncommand = {}\nargs = [{args_toml}]\n",
        toml_basic_string(&launch.command)
    );
    if !merged_env.is_empty() {
        block.push_str(&format!("\n[mcp_servers.{key}.env]\n"));
        for (k, v) in merged_env {
            block.push_str(&format!("{} = {}\n", toml_format_key(&k), toml_basic_string(&v)));
        }
    }

    if base.is_empty() {
        block
    } else {
        format!("{base}\n\n{block}")
    }
}

fn repair_codex_server_entry(
    paths: &AppPaths,
    config_path: &Path,
    server_name: &str,
    pkg: &str,
) -> Result<bool, String> {
    if !config_path.exists() {
        return Ok(false);
    }
    let content = fs::read_to_string(config_path).map_err(|e| e.to_string())?;
    if !codex_toml_has_server(&content, server_name) {
        return Ok(false);
    }
    if codex_toml_is_stale_server(&content, server_name) {
        let launch = paths.npx_launch(&["-y", pkg]);
        let next = codex_toml_upsert_server(&content, server_name, &launch);
        write_text_with_backup(config_path, &next)?;
    }
    Ok(true)
}

fn is_globally_registered_mobilerun(target: ToolkitTarget) -> (bool, PathBuf) {
    match target {
        ToolkitTarget::Antigravity => {
            let p = get_antigravity_mcp_config_path();
            (is_globally_registered_mobilerun_in_json(&p), p)
        }
        ToolkitTarget::Claude => {
            let p = get_claude_global_mcp_config_path();
            (is_globally_registered_mobilerun_in_json(&p), p)
        }
        ToolkitTarget::Codex => {
            let p = get_codex_global_config_path();
            let reg = fs::read_to_string(&p)
                .map(|raw| codex_toml_has_server(&raw, MOBILERUN_SERVER_NAME))
                .unwrap_or(false);
            (reg, p)
        }
    }
}

fn find_global_figma_config(target: ToolkitTarget) -> Option<PathBuf> {
    match target {
        ToolkitTarget::Antigravity => find_global_figma_in_json(&get_antigravity_mcp_config_path()),
        ToolkitTarget::Claude => find_global_figma_in_json(&get_claude_global_mcp_config_path()),
        ToolkitTarget::Codex => {
            let p = get_codex_global_config_path();
            let raw = fs::read_to_string(&p).ok()?;
            codex_toml_find_figma(&raw).then_some(p)
        }
    }
}

fn unregister_json_server_cleanup(config_path: &Path, server_name: &str) -> Result<(), String> {
    if !config_path.exists() {
        return Ok(());
    }
    let mut cfg = read_mcp_config(config_path)?;
    let mut changed = false;
    if let Some(servers) = cfg.get_mut("mcpServers").and_then(|v| v.as_object_mut()) {
        if servers.remove(server_name).is_some() {
            changed = true;
        }
    }
    if !changed {
        return Ok(());
    }
    let empty_servers = cfg
        .get("mcpServers")
        .and_then(|v| v.as_object())
        .map(|m| m.is_empty())
        .unwrap_or(true);
    let only_mcp_servers_key = cfg
        .as_object()
        .map(|m| m.keys().all(|k| k == "mcpServers"))
        .unwrap_or(false);
    if empty_servers && only_mcp_servers_key {
        fs::remove_file(config_path).map_err(|e| e.to_string())?;
    } else {
        write_mcp_config(config_path, &cfg)?;
    }
    Ok(())
}

fn cleanup_empty_dir_if_exists(dir: &Path) {
    if let Ok(mut entries) = fs::read_dir(dir) {
        if entries.next().is_none() {
            let _ = fs::remove_dir(dir);
        }
    }
}

// ── Mobilerun MCP ────────────────────────────────────────────────────

pub fn get_mobilerun_mcp_status(
    paths: &AppPaths,
    project_path: &str,
    target: ToolkitTarget,
) -> Value {
    let config_path = workspace_mobilerun_config_path(project_path, target);
    let (global_registered, global_config_path) = is_globally_registered_mobilerun(target);
    let status_res = match target {
        ToolkitTarget::Antigravity => {
            repair_server_entry(paths, &config_path, MOBILERUN_SERVER_NAME, MOBILERUN_PACKAGE, false)
        }
        ToolkitTarget::Claude => {
            repair_server_entry(paths, &config_path, MOBILERUN_SERVER_NAME, MOBILERUN_PACKAGE, true)
        }
        ToolkitTarget::Codex => {
            repair_codex_server_entry(paths, &config_path, MOBILERUN_SERVER_NAME, MOBILERUN_PACKAGE)
        }
    };

    match status_res {
        Ok(registered) => json!({
            "registered": registered,
            "configPath": config_path.to_string_lossy(),
            "pythonPath": "npx",
            "globalRegistered": global_registered,
            "globalConfigPath": global_config_path.to_string_lossy(),
        }),
        Err(err) => json!({
            "registered": false,
            "configPath": config_path.to_string_lossy(),
            "pythonPath": Value::Null,
            "globalRegistered": global_registered,
            "globalConfigPath": global_config_path.to_string_lossy(),
            "error": format!("Invalid config in {}: {err}", config_path.display()),
        }),
    }
}

pub fn register_mobilerun_mcp(
    paths: &AppPaths,
    project_path: &str,
    target: ToolkitTarget,
) -> Value {
    let config_path = workspace_mobilerun_config_path(project_path, target);
    let (global_registered, _) = is_globally_registered_mobilerun(target);
    let res: Result<(), String> = match target {
        ToolkitTarget::Antigravity => (|| {
            let plugin_dir = config_path.parent().ok_or("Invalid plugin dir")?;
            fs::create_dir_all(plugin_dir).map_err(|e| e.to_string())?;
            let plugin_json = json!({
                "name": "mobilerun",
                "description": "BAKit: drives a connected Android device for competitor app analysis (mobilerun MCP)."
            });
            fs::write(
                plugin_dir.join("plugin.json"),
                format!(
                    "{}\n",
                    serde_json::to_string_pretty(&plugin_json).map_err(|e| e.to_string())?
                ),
            )
            .map_err(|e| e.to_string())?;
            let mut cfg = read_mcp_config(&config_path)?;
            let existing = cfg
                .get("mcpServers")
                .and_then(|m| m.get(MOBILERUN_SERVER_NAME))
                .cloned();
            cfg["mcpServers"][MOBILERUN_SERVER_NAME] =
                npx_server_entry(paths, existing.as_ref(), MOBILERUN_PACKAGE);
            write_mcp_config(&config_path, &cfg)
        })(),
        ToolkitTarget::Claude => (|| {
            let mut cfg = read_mcp_config(&config_path)?;
            let existing = cfg
                .get("mcpServers")
                .and_then(|m| m.get(MOBILERUN_SERVER_NAME))
                .cloned();
            cfg["mcpServers"][MOBILERUN_SERVER_NAME] =
                claude_npx_server_entry(paths, existing.as_ref(), MOBILERUN_PACKAGE);
            write_mcp_config(&config_path, &cfg)
        })(),
        ToolkitTarget::Codex => (|| {
            let existing = if config_path.exists() {
                fs::read_to_string(&config_path).map_err(|e| e.to_string())?
            } else {
                String::new()
            };
            let launch = paths.npx_launch(&["-y", MOBILERUN_PACKAGE]);
            let next = codex_toml_upsert_server(&existing, MOBILERUN_SERVER_NAME, &launch);
            write_text_with_backup(&config_path, &next)
        })(),
    };

    match res {
        Ok(()) => json!({
            "success": true,
            "configPath": config_path.to_string_lossy(),
            "globalRegistered": global_registered,
        }),
        Err(err) => json!({
            "success": false,
            "error": err,
            "configPath": config_path.to_string_lossy(),
            "globalRegistered": global_registered,
        }),
    }
}

pub fn unregister_mobilerun_mcp(project_path: &str, target: ToolkitTarget) -> Value {
    let config_path = workspace_mobilerun_config_path(project_path, target);
    let res: Result<(), String> = match target {
        ToolkitTarget::Antigravity => {
            let plugin_dir = workspace_antigravity_plugin_dir(project_path, "mobilerun");
            safe_remove_path(&plugin_dir).map(|()| {
                if let Some(plugins_dir) = plugin_dir.parent() {
                    cleanup_empty_dir_if_exists(plugins_dir);
                }
            })
        }
        ToolkitTarget::Claude => unregister_json_server_cleanup(&config_path, MOBILERUN_SERVER_NAME),
        ToolkitTarget::Codex => (|| {
            if !config_path.exists() {
                return Ok(());
            }
            let content = fs::read_to_string(&config_path).map_err(|e| e.to_string())?;
            let (next, removed) = codex_toml_remove_server(&content, MOBILERUN_SERVER_NAME);
            if !removed {
                return Ok(());
            }
            if next.trim().is_empty() {
                fs::remove_file(&config_path).map_err(|e| e.to_string())?;
                if let Some(codex_dir) = config_path.parent() {
                    cleanup_empty_dir_if_exists(codex_dir);
                }
            } else {
                write_text_with_backup(&config_path, &next)?;
            }
            Ok(())
        })(),
    };

    match res {
        Ok(()) => json!({
            "success": true,
            "configPath": config_path.to_string_lossy(),
        }),
        Err(err) => json!({ "success": false, "error": err }),
    }
}

pub fn unregister_global_mobilerun_mcp(target: ToolkitTarget) -> Value {
    let (_, config_path) = is_globally_registered_mobilerun(target);
    let res: Result<(), String> = match target {
        ToolkitTarget::Antigravity | ToolkitTarget::Claude => (|| {
            if !config_path.exists() {
                return Ok(());
            }
            let mut cfg = read_mcp_config(&config_path)?;
            if let Some(servers) = cfg.get_mut("mcpServers").and_then(|v| v.as_object_mut()) {
                if servers.remove(MOBILERUN_SERVER_NAME).is_some() {
                    write_mcp_config(&config_path, &cfg)?;
                }
            }
            Ok(())
        })(),
        ToolkitTarget::Codex => (|| {
            if !config_path.exists() {
                return Ok(());
            }
            let content = fs::read_to_string(&config_path).map_err(|e| e.to_string())?;
            let (next, removed) = codex_toml_remove_server(&content, MOBILERUN_SERVER_NAME);
            if removed {
                write_text_with_backup(&config_path, &next)?;
            }
            Ok(())
        })(),
    };

    match res {
        Ok(()) => json!({ "success": true, "configPath": config_path.to_string_lossy() }),
        Err(err) => {
            json!({ "success": false, "error": err, "configPath": config_path.to_string_lossy() })
        }
    }
}

// ── Figma MCP ────────────────────────────────────────────────────────

pub fn get_figma_mcp_status(
    paths: &AppPaths,
    project_path: &str,
    target: ToolkitTarget,
) -> Value {
    let config_path = workspace_figma_config_path(project_path, target);
    let global_config = find_global_figma_config(target);
    let global_registered = global_config.is_some();
    let global_str = global_config
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());

    let status_res = match target {
        ToolkitTarget::Antigravity => {
            repair_server_entry(paths, &config_path, FIGMA_SERVER_NAME, FIGMA_PACKAGE, false)
        }
        ToolkitTarget::Claude => {
            repair_server_entry(paths, &config_path, FIGMA_SERVER_NAME, FIGMA_PACKAGE, true)
        }
        ToolkitTarget::Codex => {
            repair_codex_server_entry(paths, &config_path, FIGMA_SERVER_NAME, FIGMA_PACKAGE)
        }
    };

    match status_res {
        Ok(registered) => json!({
            "registered": registered,
            "configPath": config_path.to_string_lossy(),
            "globalRegistered": global_registered,
            "globalConfigPath": global_str,
        }),
        Err(err) => json!({
            "registered": false,
            "configPath": config_path.to_string_lossy(),
            "globalRegistered": global_registered,
            "globalConfigPath": global_str,
            "error": format!("Invalid config in {}: {err}", config_path.display()),
        }),
    }
}

pub fn register_figma_mcp(
    paths: &AppPaths,
    project_path: &str,
    target: ToolkitTarget,
) -> Value {
    let config_path = workspace_figma_config_path(project_path, target);
    if let Some(global_cfg) = find_global_figma_config(target) {
        return json!({
            "success": true,
            "skipped": true,
            "configPath": config_path.to_string_lossy(),
            "globalConfigPath": global_cfg.to_string_lossy(),
        });
    }
    let res: Result<(), String> = match target {
        ToolkitTarget::Antigravity => (|| {
            let plugin_dir = config_path.parent().ok_or("Invalid plugin dir")?;
            fs::create_dir_all(plugin_dir).map_err(|e| e.to_string())?;
            let plugin_json = json!({
                "name": "figma",
                "description": "BAKit: reads the Figma design open in Figma Desktop (figma-mcp-android plugin bridge) for BA analysis."
            });
            fs::write(
                plugin_dir.join("plugin.json"),
                format!(
                    "{}\n",
                    serde_json::to_string_pretty(&plugin_json).map_err(|e| e.to_string())?
                ),
            )
            .map_err(|e| e.to_string())?;
            let mut cfg = read_mcp_config(&config_path)?;
            let existing = cfg
                .get("mcpServers")
                .and_then(|m| m.get(FIGMA_SERVER_NAME))
                .cloned();
            cfg["mcpServers"][FIGMA_SERVER_NAME] =
                npx_server_entry(paths, existing.as_ref(), FIGMA_PACKAGE);
            write_mcp_config(&config_path, &cfg)
        })(),
        ToolkitTarget::Claude => (|| {
            let mut cfg = read_mcp_config(&config_path)?;
            let existing = cfg
                .get("mcpServers")
                .and_then(|m| m.get(FIGMA_SERVER_NAME))
                .cloned();
            cfg["mcpServers"][FIGMA_SERVER_NAME] =
                claude_npx_server_entry(paths, existing.as_ref(), FIGMA_PACKAGE);
            write_mcp_config(&config_path, &cfg)
        })(),
        ToolkitTarget::Codex => (|| {
            let existing = if config_path.exists() {
                fs::read_to_string(&config_path).map_err(|e| e.to_string())?
            } else {
                String::new()
            };
            let launch = paths.npx_launch(&["-y", FIGMA_PACKAGE]);
            let next = codex_toml_upsert_server(&existing, FIGMA_SERVER_NAME, &launch);
            write_text_with_backup(&config_path, &next)
        })(),
    };

    match res {
        Ok(()) => json!({
            "success": true,
            "skipped": false,
            "configPath": config_path.to_string_lossy(),
            "globalConfigPath": Value::Null,
        }),
        Err(err) => json!({
            "success": false,
            "error": err,
            "configPath": config_path.to_string_lossy(),
        }),
    }
}

pub fn unregister_figma_mcp(project_path: &str, target: ToolkitTarget) -> Value {
    let config_path = workspace_figma_config_path(project_path, target);
    let res: Result<(), String> = match target {
        ToolkitTarget::Antigravity => {
            let plugin_dir = workspace_antigravity_plugin_dir(project_path, "figma");
            safe_remove_path(&plugin_dir).map(|()| {
                if let Some(plugins_dir) = plugin_dir.parent() {
                    cleanup_empty_dir_if_exists(plugins_dir);
                }
            })
        }
        ToolkitTarget::Claude => unregister_json_server_cleanup(&config_path, FIGMA_SERVER_NAME),
        ToolkitTarget::Codex => (|| {
            if !config_path.exists() {
                return Ok(());
            }
            let content = fs::read_to_string(&config_path).map_err(|e| e.to_string())?;
            let (next, removed) = codex_toml_remove_server(&content, FIGMA_SERVER_NAME);
            if !removed {
                return Ok(());
            }
            if next.trim().is_empty() {
                fs::remove_file(&config_path).map_err(|e| e.to_string())?;
                if let Some(codex_dir) = config_path.parent() {
                    cleanup_empty_dir_if_exists(codex_dir);
                }
            } else {
                write_text_with_backup(&config_path, &next)?;
            }
            Ok(())
        })(),
    };

    match res {
        Ok(()) => json!({
            "success": true,
            "configPath": config_path.to_string_lossy(),
            "globalConfigPath": find_global_figma_config(target).map(|p| p.to_string_lossy().into_owned()),
        }),
        Err(err) => json!({ "success": false, "error": err }),
    }
}

// ── Instructions / Delegation Block (AGENTS.md / CLAUDE.md) ──────────

fn render_instructions_block(src_content: &str, target: ToolkitTarget) -> String {
    let trimmed = src_content.trim();
    match target {
        ToolkitTarget::Antigravity => trimmed.to_string(),
        ToolkitTarget::Claude => {
            let rewritten = rewrite_claude_tool_refs(&rewrite_claude_paths(trimmed));
            rewritten
                .replace(
                    "The rest of BAKit lives under `.claude/`",
                    "The rest of BAKit lives under `.claude/` (with shared project config at `.agents/config/ba-project-config.md`)",
                )
                .replace(
                    "The rest of BAKit lives under `.agents/`: `rules/`",
                    "The rest of BAKit lives under `.claude/`: `rules/`",
                )
                .replace(
                    "and `config/ba-project-config.md`.",
                    "and shared `.agents/config/ba-project-config.md`.",
                )
        }
        ToolkitTarget::Codex => {
            let rewritten = rewrite_codex_paths_and_refs(trimmed);
            let codex_rules_note = "\n\n## Always-on BA rules (Codex)\n\nRead and follow the BA rule files under `.agents/rules/` before starting BA work: `ba-global-rules.md`, `ba-workflow.md`, `ba-naming-convention.md`, `ba-device-automation.md`, `ba-figma.md`, `ba-markdown-formatting.md`, and `mobile-reskin-docs.md`.\n";
            let updated = rewritten.replace(
                "The rest of BAKit lives under `.agents/`: `rules/` (always-on, including `mobile-reskin-docs`), `workflows/`",
                "The rest of BAKit lives under `.codex/` (`agents/*.toml`, `prompts/*.md`) and `.agents/`: `rules/` (including `mobile-reskin-docs`), `skills/`, and `config/ba-project-config.md`; workflows are installed as Codex prompts in `.codex/prompts/`",
            );
            format!("{updated}{codex_rules_note}").trim().to_string()
        }
    }
}

pub fn get_agents_md_block_status(
    project_path: &str,
    source_path: &str,
    target: ToolkitTarget,
) -> Value {
    let agents_md_path = normalize_fs_path(project_path).join(target.instructions_filename());
    let src = normalize_fs_path(source_path);
    let source_exists = src.exists();
    if !agents_md_path.exists() {
        return json!({
            "installed": false,
            "current": false,
            "sourceExists": source_exists,
            "agentsMdPath": agents_md_path.to_string_lossy(),
        });
    }
    let content = fs::read_to_string(&agents_md_path).unwrap_or_default();
    let Some(m) = RE_AGENTS_MD_BLOCK.find(&content) else {
        return json!({
            "installed": false,
            "current": false,
            "sourceExists": source_exists,
            "agentsMdPath": agents_md_path.to_string_lossy(),
        });
    };
    let current = source_exists
        && fs::read_to_string(&src)
            .map(|s| m.as_str().contains(&render_instructions_block(&s, target)))
            .unwrap_or(false);
    json!({
        "installed": true,
        "current": current,
        "sourceExists": source_exists,
        "agentsMdPath": agents_md_path.to_string_lossy(),
    })
}

pub fn apply_agents_md_block(
    project_path: &str,
    source_path: &str,
    target: ToolkitTarget,
) -> Value {
    let agents_md_path = normalize_fs_path(project_path).join(target.instructions_filename());
    let src = normalize_fs_path(source_path);
    if !src.exists() {
        return json!({
            "success": false,
            "error": format!("Source not found: {source_path}"),
            "agentsMdPath": agents_md_path.to_string_lossy(),
        });
    }
    let src_content = match fs::read_to_string(&src) {
        Ok(c) => c,
        Err(err) => {
            return json!({
                "success": false,
                "error": err.to_string(),
                "agentsMdPath": agents_md_path.to_string_lossy(),
            });
        }
    };
    let rendered = render_instructions_block(&src_content, target);
    let block = format!("{AGENTS_MD_START}\n{rendered}\n{AGENTS_MD_END}\n");
    let created = !agents_md_path.exists();
    let existing = if created {
        String::new()
    } else {
        fs::read_to_string(&agents_md_path).unwrap_or_default()
    };

    let next = if RE_AGENTS_MD_BLOCK.is_match(&existing) {
        RE_AGENTS_MD_BLOCK
            .replace(&existing, block.as_str())
            .into_owned()
    } else if !existing.trim().is_empty() {
        format!("{block}\n{existing}")
    } else {
        block
    };

    match fs::write(&agents_md_path, next) {
        Ok(()) => json!({
            "success": true,
            "created": created,
            "agentsMdPath": agents_md_path.to_string_lossy(),
        }),
        Err(err) => json!({
            "success": false,
            "error": err.to_string(),
            "agentsMdPath": agents_md_path.to_string_lossy(),
        }),
    }
}

pub fn remove_agents_md_block(project_path: &str, target: ToolkitTarget) -> Value {
    let agents_md_path = normalize_fs_path(project_path).join(target.instructions_filename());
    if !agents_md_path.exists() {
        return json!({
            "success": true,
            "deleted": false,
            "agentsMdPath": agents_md_path.to_string_lossy(),
        });
    }
    let existing = match fs::read_to_string(&agents_md_path) {
        Ok(c) => c,
        Err(err) => {
            return json!({
                "success": false,
                "error": err.to_string(),
                "agentsMdPath": agents_md_path.to_string_lossy(),
            });
        }
    };
    let rest = RE_AGENTS_MD_BLOCK.replace(&existing, "");
    let rest_trimmed = rest.trim_start();
    if rest_trimmed.trim().is_empty() {
        match fs::remove_file(&agents_md_path) {
            Ok(()) => json!({
                "success": true,
                "deleted": true,
                "agentsMdPath": agents_md_path.to_string_lossy(),
            }),
            Err(err) => json!({
                "success": false,
                "error": err.to_string(),
                "agentsMdPath": agents_md_path.to_string_lossy(),
            }),
        }
    } else {
        match fs::write(&agents_md_path, rest_trimmed) {
            Ok(()) => json!({
                "success": true,
                "deleted": false,
                "agentsMdPath": agents_md_path.to_string_lossy(),
            }),
            Err(err) => json!({
                "success": false,
                "error": err.to_string(),
                "agentsMdPath": agents_md_path.to_string_lossy(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static TEST_COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn make_temp_dir(label: &str) -> PathBuf {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ba_space_bakit_test_{}_{}_{}",
            std::process::id(),
            label,
            id
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn test_app_paths(dir: &Path) -> AppPaths {
        AppPaths {
            resource_dir: dir.to_path_buf(),
            dev_repo_dir: None,
            user_data_dir: dir.to_path_buf(),
            is_packaged: false,
        }
    }

    fn agents_block_source() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("toolkits")
            .join("BAKit")
            .join("agents-md")
            .join("AGENTS.block.md")
    }

    #[test]
    fn claude_md_apply_status_preserve_and_remove() {
        let project = make_temp_dir("claude_md");
        let proj_str = project.to_string_lossy();
        let src_path = agents_block_source();
        let src_str = src_path.to_string_lossy();

        // Fresh create -> delete on remove
        let applied = apply_agents_md_block(&proj_str, &src_str, ToolkitTarget::Claude);
        assert_eq!(applied["success"], true);
        assert_eq!(applied["created"], true);
        assert!(project.join("CLAUDE.md").exists());

        let content = fs::read_to_string(project.join("CLAUDE.md")).unwrap();
        assert!(content.contains(".claude/agents/ba-lead.md"));
        assert!(content.contains("Agent(subagent_type=\"code-scout\""));
        assert!(!content.contains("invoke_subagent"));
        assert!(content.contains(".agents/config/ba-project-config.md"));

        let st = get_agents_md_block_status(&proj_str, &src_str, ToolkitTarget::Claude);
        assert_eq!(st["installed"], true);
        assert_eq!(st["current"], true);

        let rm = remove_agents_md_block(&proj_str, ToolkitTarget::Claude);
        assert_eq!(rm["success"], true);
        assert_eq!(rm["deleted"], true);
        assert!(!project.join("CLAUDE.md").exists());

        // Preserves existing user notes
        fs::write(project.join("CLAUDE.md"), "# My Team Notes\nKeep this.\n").unwrap();
        assert_eq!(apply_agents_md_block(&proj_str, &src_str, ToolkitTarget::Claude)["success"], true);
        let rm2 = remove_agents_md_block(&proj_str, ToolkitTarget::Claude);
        assert_eq!(rm2["deleted"], false);
        assert_eq!(
            fs::read_to_string(project.join("CLAUDE.md")).unwrap(),
            "# My Team Notes\nKeep this.\n"
        );

        let _ = fs::remove_dir_all(&project);
    }

    #[test]
    fn agents_md_apply_for_antigravity_and_codex() {
        let project = make_temp_dir("agents_md");
        let proj_str = project.to_string_lossy();
        let src_path = agents_block_source();
        let src_str = src_path.to_string_lossy();

        // Antigravity
        assert_eq!(apply_agents_md_block(&proj_str, &src_str, ToolkitTarget::Antigravity)["success"], true);
        let agy_content = fs::read_to_string(project.join("AGENTS.md")).unwrap();
        assert!(agy_content.contains("invoke_subagent"));
        assert_eq!(
            get_agents_md_block_status(&proj_str, &src_str, ToolkitTarget::Antigravity)["current"],
            true
        );

        // Codex replaces marked block in AGENTS.md with Codex adaptation + rules pointer
        assert_eq!(apply_agents_md_block(&proj_str, &src_str, ToolkitTarget::Codex)["success"], true);
        let codex_content = fs::read_to_string(project.join("AGENTS.md")).unwrap();
        assert!(codex_content.contains(".codex/agents/ba-lead.toml"));
        assert!(codex_content.contains(".codex/prompts/"));
        assert!(codex_content.contains(".agents/rules/"));
        assert!(codex_content.contains("ba-global-rules.md"));
        assert!(codex_content.contains("Always-on BA rules (Codex)"));
        assert!(!codex_content.contains("invoke_subagent"));
        assert_eq!(
            get_agents_md_block_status(&proj_str, &src_str, ToolkitTarget::Codex)["current"],
            true
        );
        assert!(codex_content.len() < 32 * 1024);

        let _ = fs::remove_dir_all(&project);
    }

    #[test]
    fn claude_mcp_json_register_repair_preserve_and_cleanup() {
        let project = make_temp_dir("claude_mcp");
        let proj_str = project.to_string_lossy();
        let paths = test_app_paths(&project);
        let mcp_path = project.join(".mcp.json");

        // Pre-seed unrelated server
        fs::write(
            &mcp_path,
            r#"{"mcpServers":{"other":{"command":"echo","args":["hi"]}}}"#,
        )
        .unwrap();

        assert_eq!(register_figma_mcp(&paths, &proj_str, ToolkitTarget::Claude)["success"], true);
        assert_eq!(register_mobilerun_mcp(&paths, &proj_str, ToolkitTarget::Claude)["success"], true);

        let cfg = read_mcp_config(&mcp_path).unwrap();
        assert_eq!(cfg["mcpServers"]["figma-mcp-android"]["type"], "stdio");
        assert_eq!(cfg["mcpServers"]["mobilerun"]["type"], "stdio");
        assert!(cfg["mcpServers"].get("other").is_some());

        // Inject stale absolute path + custom env, verify repair preserves env
        let mut stale = cfg.clone();
        stale["mcpServers"]["mobilerun"] = json!({
            "type": "stdio",
            "command": "/nonexistent/ba-space-node/node",
            "args": ["/nonexistent/ba-space-node/npx-cli.js", "-y", MOBILERUN_PACKAGE],
            "env": { "MOBILERUN_DEVICE": "SERIAL123" }
        });
        write_mcp_config(&mcp_path, &stale).unwrap();

        let st = get_mobilerun_mcp_status(&paths, &proj_str, ToolkitTarget::Claude);
        assert_eq!(st["registered"], true);
        let repaired = read_mcp_config(&mcp_path).unwrap();
        assert_ne!(repaired["mcpServers"]["mobilerun"]["command"], "/nonexistent/ba-space-node/node");
        assert_eq!(repaired["mcpServers"]["mobilerun"]["env"]["MOBILERUN_DEVICE"], "SERIAL123");
        assert_eq!(repaired["mcpServers"]["mobilerun"]["type"], "stdio");

        // Unregister BAKit servers leaves `other` intact
        assert_eq!(unregister_figma_mcp(&proj_str, ToolkitTarget::Claude)["success"], true);
        assert_eq!(unregister_mobilerun_mcp(&proj_str, ToolkitTarget::Claude)["success"], true);
        assert!(mcp_path.exists());
        let after = read_mcp_config(&mcp_path).unwrap();
        assert!(after["mcpServers"].get("other").is_some());
        assert!(after["mcpServers"].get("figma-mcp-android").is_none());
        assert!(after["mcpServers"].get("mobilerun").is_none());

        // When only BAKit server exists, unregister deletes .mcp.json
        fs::remove_file(&mcp_path).unwrap();
        assert_eq!(register_mobilerun_mcp(&paths, &proj_str, ToolkitTarget::Claude)["success"], true);
        assert!(mcp_path.exists());
        assert_eq!(unregister_mobilerun_mcp(&proj_str, ToolkitTarget::Claude)["success"], true);
        assert!(!mcp_path.exists());

        let _ = fs::remove_dir_all(&project);
    }

    #[test]
    fn codex_toml_helpers_preserve_comments_env_and_windows_paths() {
        let initial = "\
# User Codex config
model = \"gpt-5\"

[mcp_servers.other]
command = \"echo\"
args = [\"ok\"]

[mcp_servers.mobilerun]
command = \"C:\\\\missing\\\\node.exe\"
args = [\"C:\\\\missing\\\\npx-cli.js\", \"-y\", \"@impeterwayne/mobilerun-mcp@latest\"]

[mcp_servers.mobilerun.env]
MOBILERUN_DEVICE = \"R58RB1XWAKJ\"
";
        assert!(codex_toml_has_server(initial, "mobilerun"));
        assert!(codex_toml_is_stale_server(initial, "mobilerun"));
        assert!(!codex_toml_find_figma(initial));

        let mut env = HashMap::new();
        env.insert("PATH".to_string(), r"C:\Node\bin".to_string());
        let launch = NpxLaunch {
            command: r"C:\Node\node.exe".to_string(),
            args: vec![
                r"C:\Node\npx-cli.js".to_string(),
                "-y".to_string(),
                MOBILERUN_PACKAGE.to_string(),
            ],
            env: Some(env),
        };
        let updated = codex_toml_upsert_server(initial, "mobilerun", &launch);
        assert!(updated.contains("# User Codex config"));
        assert!(updated.contains("[mcp_servers.other]"));
        assert!(updated.contains("command = \"C:\\\\Node\\\\node.exe\""));
        assert!(updated.contains("MOBILERUN_DEVICE = \"R58RB1XWAKJ\""));
        assert!(updated.contains("PATH = \"C:\\\\Node\\\\bin\""));

        let disabled = "[mcp_servers.figma-mcp-android]\nenabled = false\ncommand = \"npx\"\n";
        assert!(!codex_toml_has_server(disabled, "figma-mcp-android"));
        assert!(!codex_toml_find_figma(disabled));

        let (removed, did_remove) = codex_toml_remove_server(&updated, "mobilerun");
        assert!(did_remove);
        assert!(!codex_toml_has_server(&removed, "mobilerun"));
        assert!(removed.contains("# User Codex config"));
        assert!(removed.contains("[mcp_servers.other]"));
        assert!(!removed.contains("MOBILERUN_DEVICE"));
    }

    #[test]
    fn codex_config_toml_register_status_and_cleanup() {
        let project = make_temp_dir("codex_mcp");
        let proj_str = project.to_string_lossy();
        let paths = test_app_paths(&project);
        let cfg_path = project.join(".codex/config.toml");

        assert_eq!(register_figma_mcp(&paths, &proj_str, ToolkitTarget::Codex)["success"], true);
        assert_eq!(register_mobilerun_mcp(&paths, &proj_str, ToolkitTarget::Codex)["success"], true);
        assert!(cfg_path.exists());
        assert_eq!(get_figma_mcp_status(&paths, &proj_str, ToolkitTarget::Codex)["registered"], true);
        assert_eq!(get_mobilerun_mcp_status(&paths, &proj_str, ToolkitTarget::Codex)["registered"], true);

        let raw = fs::read_to_string(&cfg_path).unwrap();
        assert!(raw.contains("[mcp_servers.figma-mcp-android]"));
        assert!(raw.contains("[mcp_servers.mobilerun]"));

        assert_eq!(unregister_figma_mcp(&proj_str, ToolkitTarget::Codex)["success"], true);
        assert!(cfg_path.exists());
        assert_eq!(unregister_mobilerun_mcp(&proj_str, ToolkitTarget::Codex)["success"], true);
        assert!(!cfg_path.exists());
        assert!(project.join(".codex/config.toml.bak").exists());

        let _ = fs::remove_dir_all(&project);
    }
}
