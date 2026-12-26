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

const CLAUDE_MODEL: &str = "claude-haiku-5-5";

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
/// Needs an AI on this computer: a plain question becomes valid steps for the example data.
/// Sends only the description of the made-up example data.
#[test]
#[ignore]
fn live_plan() {
    let Some(backend) = detect().into_iter().find(|b| b.name == "Claude Code") else { return };
    let (data, registry) = (crate::data::example_cars(), crate::registry::shipped().unwrap());
    let context = dataset_context(&data, Privacy::MetadataOnly);
    let plan = plan(&backend, "Describe price and mpg, then model price from mpg and weight", &context).unwrap();
    assert!(plan.steps.len() >= 2, "{plan:?}");
    for s in &plan.steps { println!("{:?}", crate::registry::commands(&registry, s).unwrap()); crate::registry::validate_args(&registry, s, &data).unwrap(); }
}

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

/// Ask the AI for steps from the procedure registry, or a draft when none fits.
pub fn plan(backend: &Backend, request: &str, context: &str) -> Result<crate::registry::Plan, String> {
    let prompt = format!(
        "Choose the statistical procedures for the person's request, in order. Use only the procedures listed. \
         Return only JSON: {{\"steps\":[{{\"procedure\":\"id\",\"arguments\":{{...}}}}]}}. Use arrays for variable lists and booleans for switches. \
         Use only variables in the dataset. If no listed procedure fits, return {{\"steps\":[],\"draft\":{{\"language\":\"stata\" or \"r\",\"code\":\"...\"}}}}; \
         in R code the dataset is the data frame pelican_data. Do not run anything.\n\nProcedures:\n{}\n\nPerson's request:\n{request}\n\n{context}",
        crate::registry::PROCEDURES_JSON
    );
    let answer = match &backend.driver {
        Driver::OpenAi { base, model, key } => openai(base, model, key.as_deref(), &prompt),
        Driver::Anthropic { key } => anthropic(key, &prompt),
        Driver::Harness { program, adapter } => harness(program, *adapter, &prompt),
    }?;
    crate::registry::plan(&answer)
}

/// POST JSON and return the text at `at` in the answer.
fn post(url: &str, headers: &[(&str, String)], body: serde_json::Value, at: &str) -> Result<String, String> {
    let mut request = ureq::post(url).timeout(Duration::from_secs(90)).set("Content-Type", "application/json");
    for (name, value) in headers { request = request.set(name, value); }
    let text = match request.send_string(&body.to_string()) {
        Ok(r) | Err(ureq::Error::Status(_, r)) => r.into_string().map_err(|e| format!("The AI returned unreadable data: {e}"))?,
        Err(e) => return Err(format!("AI request failed: {e}")),
    };
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|_| "The AI service did not answer with JSON.".to_string())?;
    json.pointer(at).and_then(|v| v.as_str()).map(String::from)
        .ok_or_else(|| json.pointer("/error/message").and_then(|v| v.as_str()).unwrap_or("The AI response did not contain an answer.").to_string())
}

fn openai(base: &str, model: &str, key: Option<&str>, prompt: &str) -> Result<String, String> {
    let headers: Vec<_> = key.map(|k| ("Authorization", format!("Bearer {k}"))).into_iter().collect();
    post(&format!("{}/chat/completions", base.trim_end_matches('/')), &headers,
        serde_json::json!({ "model": model, "messages": [{ "role": "user", "content": prompt }] }), "/choices/0/message/content")
}

fn anthropic(key: &str, prompt: &str) -> Result<String, String> {
    post("https://api.anthropic.com/v1/messages", &[("x-api-key", key.to_string()), ("anthropic-version", "2023-06-01".into())],
        serde_json::json!({ "model": CLAUDE_MODEL, "max_tokens": 4096, "messages": [{ "role": "user", "content": prompt }] }), "/content/0/text")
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
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|_| "Gemini did not answer with JSON.".to_string())?;
        return json["response"].as_str().map(String::from).ok_or_else(|| "Gemini returned no answer.".into());
    }
    Ok(text)
}
