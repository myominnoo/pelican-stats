use std::io::Write;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Privacy {
    #[default]
    MetadataOnly,
    IncludeRows,
}

pub fn dataset_context(data: &crate::data::Dataset, privacy: Privacy) -> String {
    let mut context = crate::ai_meta::describe(data);
    if privacy == Privacy::MetadataOnly {
        return context;
    }
    context.push_str("Row values (sharing enabled in Settings):\n");
    context.push_str(&data.vars.iter().map(|var| var.name.as_str()).collect::<Vec<_>>().join("\t"));
    context.push('\n');
    for row in 0..data.nobs() {
        let values = data.vars.iter().map(|var| format!("{:?}", var.cell(row))).collect::<Vec<_>>();
        context.push_str(&values.join("\t"));
        context.push('\n');
    }
    context
}

#[derive(Clone, Copy, PartialEq)]
pub enum BackendKind { Provider, Harness }

#[derive(Clone)]
pub struct Backend {
    pub name: String,
    pub detail: String,
    pub kind: BackendKind,
    driver: Driver,
}

#[derive(Clone)]
enum Driver {
    OpenAi { base: String, model: String, key: Option<String> },
    Anthropic { key: String },
    Harness { program: PathBuf, adapter: Harness },
}

#[derive(Clone, Copy)]
enum Harness { Codex, Claude, Gemini }

pub fn detect() -> Vec<Backend> {
    detect_with(
        |name| std::env::var(name).ok(),
        port_open,
        find_program,
    )
}

fn detect_with(
    env: impl Fn(&str) -> Option<String>,
    service_running: impl Fn(&str) -> bool,
    program_path: impl Fn(&str) -> Option<PathBuf>,
) -> Vec<Backend> {
    let mut out = Vec::new();
    add_key_provider(&mut out, env("OPENAI_API_KEY"), "OpenAI", "OPENAI_API_KEY", "https://api.openai.com/v1", "gpt-4.1-mini");
    add_key_provider(&mut out, env("OPENROUTER_API_KEY"), "OpenRouter", "OPENROUTER_API_KEY", "https://openrouter.ai/api/v1", "openai/gpt-4.1-mini");
    if let Some(key) = env("ANTHROPIC_API_KEY") {
        if !key.trim().is_empty() {
            out.push(Backend { name: "Claude API".into(), detail: "Found ANTHROPIC_API_KEY".into(), kind: BackendKind::Provider, driver: Driver::Anthropic { key } });
        }
    }
    if let Some(key) = env("GEMINI_API_KEY") {
        if !key.trim().is_empty() {
            out.push(Backend {
                name: "Gemini API".into(), detail: "Found GEMINI_API_KEY".into(), kind: BackendKind::Provider,
                driver: Driver::OpenAi { base: "https://generativelanguage.googleapis.com/v1beta/openai".into(), model: "gemini-2.5-flash".into(), key: Some(key) },
            });
        }
    }
    for (name, base, model) in [
        ("Ollama", "http://127.0.0.1:11434/v1", "llama3.2"),
        ("LM Studio", "http://127.0.0.1:1234/v1", "local-model"),
    ] {
        if service_running(base) {
            out.push(Backend { name: format!("{name} (local)"), detail: format!("Found running at {base}"), kind: BackendKind::Provider, driver: Driver::OpenAi { base: base.into(), model: model.into(), key: None } });
        }
    }
    for (name, program, adapter) in [
        ("Claude Code", "claude", Harness::Claude),
        ("Codex", "codex", Harness::Codex),
        ("Gemini CLI", "gemini", Harness::Gemini),
    ] {
        if let Some(path) = program_path(program) {
            out.push(Backend { name: name.into(), detail: format!("Found at {}", path.display()), kind: BackendKind::Harness, driver: Driver::Harness { program: path, adapter } });
        }
    }
    out
}

fn add_key_provider(out: &mut Vec<Backend>, key: Option<String>, name: &str, variable: &str, base: &str, model: &str) {
    if let Some(key) = key {
        if !key.trim().is_empty() {
            out.push(Backend { name: name.into(), detail: format!("Found {variable}"), kind: BackendKind::Provider, driver: Driver::OpenAi { base: base.into(), model: model.into(), key: Some(key) } });
        }
    }
}

#[cfg(test)]
mod detect_tests {
    use super::{detect_with, BackendKind};
    use std::path::PathBuf;

    #[test]
    fn detect() {
        let env = |name: &str| match name {
            "OPENAI_API_KEY" => Some("openai-key".into()),
            "ANTHROPIC_API_KEY" => Some("anthropic-key".into()),
            "GEMINI_API_KEY" => Some("gemini-key".into()),
            "OPENROUTER_API_KEY" => Some("   ".into()),
            _ => None,
        };
        let backends = detect_with(
            env,
            |base| base.contains("11434"),
            |name| (name != "gemini").then(|| PathBuf::from("/tools").join(name)),
        );

        let names: Vec<_> = backends.iter().map(|backend| backend.name.as_str()).collect();
        assert_eq!(names, ["OpenAI", "Claude API", "Gemini API", "Ollama (local)", "Claude Code", "Codex"]);
        assert_eq!(backends.iter().filter(|backend| backend.kind == BackendKind::Provider).count(), 4);
        assert_eq!(backends.iter().filter(|backend| backend.kind == BackendKind::Harness).count(), 2);

        let none = detect_with(|_| None, |_| false, |_| None);
        assert!(none.is_empty());
    }
}

#[cfg(test)]
#[test]
fn no_raw_data() {
    use crate::data::{Col, Dataset, Var};

    let data = Dataset {
        vars: vec![Var { name: "note".into(), label: "Private note".into(), col: Col::Str(vec!["secret row value".into()]).into() }],
        ..Default::default()
    };

    let privacy = Privacy::default();
    assert!(privacy == Privacy::MetadataOnly);
    assert!(!dataset_context(&data, privacy).contains("secret row value"));
    assert!(dataset_context(&data, Privacy::IncludeRows).contains("secret row value"));
}

fn port_open(base: &str) -> bool {
    let host = base.split("://").nth(1).unwrap_or(base).split('/').next().unwrap_or_default();
    let addresses: Vec<SocketAddr> = host.to_socket_addrs().map(|a| a.collect()).unwrap_or_default();
    addresses.iter().any(|a| TcpStream::connect_timeout(a, Duration::from_millis(180)).is_ok())
}

fn find_program(name: &str) -> Option<PathBuf> {
    let executable = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    std::env::var_os("PATH").into_iter().flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).map(|d| d.join(&executable)).find(|p| p.is_file())
}

pub fn generate(backend: &Backend, request: &str, language: &str) -> Result<String, String> {
    let prompt = format!(
        "You write {language} code for Pelican Stats. Return only the command or R code, without Markdown fences or explanation. Do not run anything. The person asks: {request}"
    );
    let answer = match &backend.driver {
        Driver::OpenAi { base, model, key } => openai(base, model, key.as_deref(), &prompt),
        Driver::Anthropic { key } => anthropic(key, &prompt),
        Driver::Harness { program, adapter } => harness(program, *adapter, &prompt),
    }?;
    let cleaned = answer.trim().trim_start_matches("```stata").trim_start_matches("```r").trim_start_matches("```").trim_end_matches("```").trim().to_string();
    if cleaned.is_empty() { Err("The AI returned no command.".into()) } else { Ok(cleaned) }
}

pub fn select_procedure(backend: &Backend, request: &str, data: &crate::data::Dataset, privacy: Privacy) -> Result<crate::registry::Selection, String> {
    let registry = crate::registry::shipped()?;
    let prompt = format!(
        "Select exactly one supported procedure for the person's request. Return only JSON shaped as {{\"procedure\":\"id\",\"arguments\":{{...}}}}. Use arrays for variable lists and booleans for switches. Do not invent variables.\n\nProcedures:\n{}\n\nPerson's request:\n{}\n\n{}",
        crate::registry::PROCEDURES_JSON, request, dataset_context(data, privacy)
    );
    let answer = match &backend.driver {
        Driver::OpenAi { base, model, key } => openai(base, model, key.as_deref(), &prompt),
        Driver::Anthropic { key } => anthropic(key, &prompt),
        Driver::Harness { program, adapter } => harness(program, *adapter, &prompt),
    }?;
    let selected = crate::registry::selection(&answer)?;
    crate::registry::validate_args(&registry, &selected, data)?;
    Ok(selected)
}

fn curl_json(url: &str, headers: &[String], body: &str) -> Result<String, String> {
    let mut command = Command::new("curl");
    command.args(["--silent", "--show-error", "--fail-with-body", "--max-time", "90", "-X", "POST", url, "-H", "Content-Type: application/json"]);
    for header in headers { command.args(["-H", header]); }
    let mut child = command.args(["--data-binary", "@-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Could not start curl: {e}"))?;
    child.stdin.as_mut().ok_or("Could not open the AI request.")?.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        let body = String::from_utf8_lossy(&output.stdout);
        return Err(format!("AI request failed: {}", if detail.trim().is_empty() { body.trim() } else { detail.trim() }));
    }
    String::from_utf8(output.stdout).map_err(|e| format!("The AI returned unreadable data: {e}"))
}

fn openai(base: &str, model: &str, key: Option<&str>, prompt: &str) -> Result<String, String> {
    let mut headers = Vec::new();
    if let Some(key) = key { headers.push(format!("Authorization: Bearer {key}")); }
    let body = format!(r#"{{"model":"{}","messages":[{{"role":"user","content":"{}"}}]}}"#, json_escape(model), json_escape(prompt));
    let value = curl_json(&format!("{}/chat/completions", base.trim_end_matches('/')), &headers, &body)?;
    json_string(&value, "content").ok_or_else(|| api_error(&value))
}

fn anthropic(key: &str, prompt: &str) -> Result<String, String> {
    let headers = vec![format!("x-api-key: {key}"), "anthropic-version: 2023-06-01".into()];
    let body = format!(r#"{{"model":"claude-3-5-haiku-latest","max_tokens":1024,"messages":[{{"role":"user","content":"{}"}}]}}"#, json_escape(prompt));
    let value = curl_json("https://api.anthropic.com/v1/messages", &headers, &body)?;
    json_string(&value, "text").ok_or_else(|| api_error(&value))
}

fn api_error(value: &str) -> String {
    json_string(value, "message").unwrap_or_else(|| "The AI response did not contain a command.".into())
}

fn harness(program: &Path, adapter: Harness, prompt: &str) -> Result<String, String> {
    let mut command = Command::new(program);
    match adapter {
        Harness::Codex => { command.args(["exec", "--skip-git-repo-check", "--sandbox", "read-only", "-"]); }
        Harness::Claude => { command.args(["-p", "--output-format", "text", "--tools", ""]); }
        Harness::Gemini => { command.args(["--output-format", "json", "-p", ""]); }
    }
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Could not start {}: {e}", program.display()))?;
    child.stdin.as_mut().ok_or("Could not send the request to the AI.")?.write_all(prompt.as_bytes()).map_err(|e| e.to_string())?;
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().lines().next().unwrap_or("The AI command failed.").to_string());
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if matches!(adapter, Harness::Gemini) {
        return json_string(&text, "response").ok_or_else(|| api_error(&text));
    }
    Ok(text)
}

fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"), c if c < ' ' => out.push(' '), c => out.push(c),
        }
    }
    out
}

fn json_string(text: &str, key: &str) -> Option<String> {
    let marker = format!("\"{key}\"");
    let tail = text.split(&marker).nth(1)?;
    let tail = tail.split_once(':')?.1.trim_start();
    let mut chars = tail.chars();
    if chars.next()? != '"' { return None; }
    let mut out = String::new();
    let mut escaped = false;
    while let Some(c) = chars.next() {
        if escaped {
            match c {
                'n' => out.push('\n'), 'r' => out.push('\r'), 't' => out.push('\t'),
                '"' => out.push('"'), '\\' => out.push('\\'), '/' => out.push('/'),
                'u' => {
                    let code: String = chars.by_ref().take(4).collect();
                    if let Ok(value) = u32::from_str_radix(&code, 16) { if let Some(ch) = char::from_u32(value) { out.push(ch); } }
                }
                other => out.push(other),
            }
            escaped = false;
        } else if c == '\\' { escaped = true; } else if c == '"' { return Some(out); } else { out.push(c); }
    }
    None
}
