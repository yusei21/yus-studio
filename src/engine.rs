// Direct, non-interactive agent execution in the same Git repository for all stages.
use crate::runtime::Runtime;
use serde_json::{Value, json};
use std::process::Stdio;
use std::{
    collections::BTreeMap,
    hash::{Hash, Hasher},
    io::Read,
    path::{Component, Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    time::timeout,
};

async fn git(cwd: &Path, args: &[&str]) -> Result<String, String> {
    let out = timeout(
        Duration::from_secs(20),
        Command::new("git")
            .current_dir(cwd)
            .args(args)
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| "Git excedeu o limite de tempo.")?
    .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr)
            .chars()
            .take(2000)
            .collect());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
pub fn root(runtime: &Runtime) -> Result<PathBuf, String> {
    runtime
        .root
        .as_ref()
        .ok_or("Configure a pasta de projetos.")?
        .canonicalize()
        .map_err(|e| format!("Workspace: {e}"))
}
pub fn checked_path(runtime: &Runtime, workspace: &str) -> Result<PathBuf, String> {
    let base = root(runtime)?;
    let input = Path::new(workspace);
    let relative = if input.is_absolute() {
        input
            .strip_prefix(&base)
            .map_err(|_| "Caminho fora do workspace.")?
    } else {
        input
    };
    if relative.as_os_str().is_empty()
        || relative
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err("Informe uma subpasta de projeto, sem .. ou / na raiz.".into());
    }
    if relative
        .components()
        .next()
        .is_some_and(|c| c.as_os_str() == ".yus-studio-trash")
    {
        return Err("A lixeira é reservada ao Studio.".into());
    }
    let mut path = base;
    // Reject symlinks rather than following them across the boundary.
    for component in relative.components() {
        path.push(component.as_os_str());
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err("Caminho de projeto inválido ou link simbólico.".into());
            }
        }
    }
    Ok(path)
}
pub async fn prepare(runtime: &Runtime, workspace: &str) -> Result<PathBuf, String> {
    let cwd = checked_path(runtime, workspace)?;
    std::fs::create_dir_all(&cwd).map_err(|e| e.to_string())?;
    if !cwd.join(".git").exists() {
        if std::fs::read_dir(&cwd)
            .map_err(|e| e.to_string())?
            .next()
            .is_some()
        {
            return Err("A pasta existe mas não é um repositório Git vazio. Escolha uma pasta nova ou um repositório Git.".into());
        }
        git(&cwd, &["init", "-q"]).await?;
    }
    let top = git(&cwd, &["rev-parse", "--show-toplevel"]).await?;
    if Path::new(top.trim())
        .canonicalize()
        .map_err(|e| e.to_string())?
        != cwd.canonicalize().map_err(|e| e.to_string())?
    {
        return Err("Escolha a raiz do repositório Git.".into());
    }
    if git(&cwd, &["rev-parse", "--verify", "HEAD"]).await.is_err() {
        let status = git(&cwd, &["status", "--porcelain"]).await?;
        if !status.trim().is_empty() {
            return Err("O repositório não tem commit inicial e contém arquivos. Faça o commit inicial manualmente para preservar seus dados.".into());
        }
        git(
            &cwd,
            &[
                "-c",
                "user.name=YUS Studio",
                "-c",
                "user.email=studio@local.invalid",
                "commit",
                "--allow-empty",
                "-m",
                "Initialize workspace",
            ],
        )
        .await?;
    }
    Ok(cwd)
}
fn safe_file(path: &str) -> bool {
    let p = Path::new(path);
    p.components().all(|c| match c {
        Component::Normal(n) => {
            let n = n.to_string_lossy().to_lowercase();
            !n.starts_with('.')
                && !matches!(
                    n.as_str(),
                    "node_modules"
                        | "target"
                        | "vendor"
                        | "dist"
                        | "build"
                        | "credentials"
                        | "secrets"
                )
                && !n.contains("secret")
                && !n.contains("credential")
                && !n.ends_with(".pem")
                && !n.ends_with(".key")
                && !n.ends_with(".p12")
        }
        _ => false,
    })
}
async fn names(cwd: &Path) -> Result<Vec<String>, String> {
    let raw = git(
        cwd,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ],
    )
    .await?;
    let mut files: Vec<_> = raw
        .split('\0')
        .filter(|p| !p.is_empty() && safe_file(p))
        .filter_map(|name| {
            let p = cwd.join(name);
            let meta = p.symlink_metadata().ok()?;
            if !meta.is_file() || !p.canonicalize().ok()?.starts_with(cwd) {
                return None;
            }
            Some(name.to_string())
        })
        .collect();
    files.sort();
    files.dedup();
    files.truncate(1000);
    Ok(files)
}
pub async fn files(cwd: &Path) -> Result<Value, String> {
    if !cwd.join(".git").exists() {
        return Ok(json!({"files":[],"status":"Workspace ainda não criado."}));
    }
    let cwd = cwd.canonicalize().map_err(|e| e.to_string())?;
    let list = names(&cwd).await?;
    let status = git(&cwd, &["status", "--short"]).await?;
    Ok(json!({"files":list,"status":status.chars().take(12000).collect::<String>()}))
}
pub async fn preview(cwd: &Path, file: &str) -> Result<String, String> {
    if !safe_file(file) || file.is_empty() {
        return Err("Arquivo indisponível.".into());
    }
    let cwd = cwd.canonicalize().map_err(|e| e.to_string())?;
    if !names(&cwd).await?.iter().any(|n| n == file) {
        return Err("Arquivo não encontrado no repositório.".into());
    }
    let p = cwd.join(file);
    if !p
        .canonicalize()
        .map_err(|e| e.to_string())?
        .starts_with(&cwd)
        || !p.symlink_metadata().map_err(|e| e.to_string())?.is_file()
    {
        return Err("Arquivo fora do projeto.".into());
    }
    let mut buf = Vec::new();
    std::fs::File::open(p)
        .map_err(|e| e.to_string())?
        .take(65536)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    String::from_utf8(buf).map_err(|_| "Arquivo binário; prévia indisponível.".into())
}
pub async fn code_snapshot(cwd: &Path) -> Result<BTreeMap<String, u64>, String> {
    let mut result = BTreeMap::new();
    for name in names(cwd).await? {
        if !matches!(
            Path::new(&name).extension().and_then(|e| e.to_str()),
            Some(
                "rs" | "js"
                    | "jsx"
                    | "ts"
                    | "tsx"
                    | "py"
                    | "go"
                    | "java"
                    | "kt"
                    | "cs"
                    | "c"
                    | "cpp"
                    | "h"
                    | "html"
                    | "css"
                    | "vue"
                    | "svelte"
                    | "rb"
                    | "php"
                    | "swift"
                    | "dart"
                    | "sql"
                    | "sh"
            )
        ) {
            continue;
        }
        let mut data = Vec::new();
        if std::fs::File::open(cwd.join(&name))
            .and_then(|f| f.take(2_000_000).read_to_end(&mut data))
            .is_ok()
        {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            data.hash(&mut hasher);
            result.insert(name, hasher.finish());
        }
    }
    Ok(result)
}
pub fn binary(provider: &str) -> PathBuf {
    let (var, default) = if provider == "codex" {
        ("STUDIO_CODEX_BIN", "codex")
    } else {
        ("STUDIO_CLAUDE_BIN", "claude")
    };
    std::env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(default))
}
pub async fn version(provider: &str) -> Option<String> {
    let out = timeout(
        Duration::from_secs(5),
        Command::new(binary(provider))
            .arg("--version")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&out.stdout)
            .chars()
            .take(160)
            .collect::<String>()
            .trim()
            .to_owned(),
    )
}
pub async fn models(runtime: &Runtime) -> Vec<String> {
    let Ok(client) = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(3))
        .build()
    else {
        return vec![];
    };
    let Ok(response) = client
        .get(format!(
            "http://127.0.0.1:{}/api/tags",
            runtime.ollama_port.unwrap_or(11434)
        ))
        .send()
        .await
    else {
        return vec![];
    };
    let Ok(body) = response.json::<Value>().await else {
        return vec![];
    };
    body["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["name"].as_str())
        .filter(|name| !name.to_ascii_lowercase().contains("cloud"))
        .take(100)
        .map(str::to_owned)
        .collect()
}
// Keep human-readable output, not raw protocol reasoning or tool payloads.
fn event(provider: &str, line: &str, completed: &mut bool, failed: &mut bool) -> Option<String> {
    let data: Value = serde_json::from_str(line).ok()?;
    let kind = data["type"].as_str()?;
    if provider == "codex" {
        match kind {
            "turn.completed" => {
                *completed = true;
                Some("Codex confirmou o fim da etapa.".into())
            }
            "turn.failed" | "error" => {
                *failed = true;
                Some(format!(
                    "Codex: {}",
                    data["error"]["message"]
                        .as_str()
                        .or(data["message"].as_str())
                        .unwrap_or("erro de execução")
                ))
            }
            "item.completed" => match data["item"]["type"].as_str() {
                Some("agent_message") => data["item"]["text"].as_str().map(str::to_owned),
                Some("command_execution") => Some(format!(
                    "Comando concluído: {} (exit {})",
                    data["item"]["command"].as_str().unwrap_or(""),
                    data["item"]["exit_code"]
                )),
                Some("file_change") => Some("Alteração de arquivos registrada pelo Codex.".into()),
                _ => None,
            },
            "turn.started" => Some("Codex iniciou a etapa.".into()),
            _ => None,
        }
    } else {
        match kind {
            "result" => {
                *completed = data["is_error"].as_bool() == Some(false)
                    && data["subtype"].as_str() == Some("success");
                *failed = !*completed;
                Some(
                    data["result"]
                        .as_str()
                        .unwrap_or("Claude retornou resultado.")
                        .to_owned(),
                )
            }
            "assistant" => {
                let lines: Vec<String> = data["message"]["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|part| match part["type"].as_str() {
                        Some("text") => part["text"].as_str().map(str::to_owned),
                        Some("tool_use") => {
                            let name = part["name"].as_str().unwrap_or("ferramenta");
                            let detail = match name {
                                "Bash" => part["input"]["command"].as_str(),
                                "Read" | "Write" | "Edit" | "MultiEdit" => {
                                    part["input"]["file_path"].as_str()
                                }
                                "Glob" | "Grep" => part["input"]["pattern"].as_str(),
                                _ => None,
                            };
                            Some(format!(
                                "Claude: {name}{}",
                                detail
                                    .map(|d| format!(
                                        " — {}",
                                        d.chars().take(1000).collect::<String>()
                                    ))
                                    .unwrap_or_default()
                            ))
                        }
                        _ => None,
                    })
                    .collect();
                if lines.is_empty() {
                    None
                } else {
                    Some(lines.join("\n"))
                }
            }
            "user" => {
                let lines: Vec<String> = data["message"]["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|part| part["type"] == "tool_result")
                    .map(|part| {
                        format!(
                            "Ferramenta retornou {}",
                            if part["is_error"].as_bool() == Some(true) {
                                "erro"
                            } else {
                                "resultado"
                            }
                        )
                    })
                    .collect();
                if lines.is_empty() {
                    None
                } else {
                    Some(lines.join("\n"))
                }
            }
            "system" if data["subtype"] == "init" => Some("Sessão Claude iniciada.".into()),
            "system" if data["subtype"] == "status" => data["status"]
                .as_str()
                .map(|status| format!("Claude: {status}")),
            _ => None,
        }
    }
}
fn is_test_command(command: &str) -> bool {
    let c = command.to_ascii_lowercase();
    [
        "cargo test",
        "npm test",
        "npm run test",
        "pnpm test",
        "yarn test",
        "pytest",
        "python -m unittest",
        "python3 -m unittest",
        "go test",
        "dotnet test",
        "mvn test",
        "gradle test",
        "./gradlew test",
        "bun test",
        "deno test",
        "vitest",
        "playwright test",
        "make test",
    ]
    .iter()
    .any(|needle| c.contains(needle))
}
fn observe_test(
    provider: &str,
    line: &str,
    ids: &mut std::collections::HashSet<String>,
    passed: &mut bool,
) {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return;
    };
    if provider == "codex" {
        if v["type"] == "item.completed"
            && v["item"]["type"] == "command_execution"
            && v["item"]["exit_code"].as_i64() == Some(0)
            && v["item"]["command"].as_str().is_some_and(is_test_command)
        {
            *passed = true;
        }
    } else {
        if v["type"] == "assistant" {
            for c in v["message"]["content"].as_array().into_iter().flatten() {
                if c["type"] == "tool_use"
                    && c["name"] == "Bash"
                    && c["input"]["command"].as_str().is_some_and(is_test_command)
                {
                    if let Some(id) = c["id"].as_str() {
                        ids.insert(id.to_owned());
                    }
                }
            }
        }
        if v["type"] == "user" {
            for c in v["message"]["content"].as_array().into_iter().flatten() {
                if c["type"] == "tool_result"
                    && c["is_error"].as_bool() != Some(true)
                    && c["tool_use_id"].as_str().is_some_and(|id| ids.contains(id))
                {
                    *passed = true;
                }
            }
        }
    }
}
pub async fn execute<F: FnMut(&str)>(
    provider: &str,
    cwd: &Path,
    prompt: &str,
    require_test: bool,
    mut cancel: tokio::sync::watch::Receiver<bool>,
    mut log: F,
) -> Result<(), String> {
    let mut command = Command::new(binary(provider));
    if provider == "codex" {
        command.args(["exec", "--json", "--sandbox", "workspace-write", prompt]);
    } else if provider == "claude" {
        command.args([
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--permission-mode",
            "acceptEdits",
            prompt,
        ]);
    } else {
        return Err("Provedor de agente inválido.".into());
    }
    crate::process::isolate(&mut command);
    if *cancel.borrow() {
        return Err("Execução cancelada.".into());
    }
    let mut child = command
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Não foi possível iniciar {provider}: {e}"))?;
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut stderr = BufReader::new(child.stderr.take().unwrap()).lines();
    let mut completed = false;
    let mut test_passed = false;
    let mut test_ids = std::collections::HashSet::new();
    let mut failed = false;
    let mut out_done = false;
    let mut err_done = false;
    let run = async {
        while !out_done || !err_done {
            tokio::select! {
                line=stdout.next_line(),if !out_done=>match line.map_err(|e|e.to_string())?{
                    Some(line)=>{observe_test(provider,&line,&mut test_ids,&mut test_passed);if let Some(msg)=event(provider,&line,&mut completed,&mut failed){log(&msg.chars().take(16000).collect::<String>());}},
                    None=>out_done=true,
                },
                line=stderr.next_line(),if !err_done=>match line.map_err(|e|e.to_string())?{
                    Some(line)=>log(&line.chars().take(2000).collect::<String>()),
                    None=>err_done=true,
                }
            }
        }
        let status = child.wait().await.map_err(|e| e.to_string())?;
        if !status.success() || !completed || failed {
            return Err(format!(
                "Agente não confirmou conclusão bem-sucedida ({status}). Verifique login, permissões e logs."
            ));
        }
        if require_test && !test_passed {
            return Err("Nenhum comando de teste reconhecido foi concluído com sucesso. Verifique permissões e logs.".into());
        }
        if require_test {
            log("Evidência de comando de teste bem-sucedido detectada; revise a cobertura.");
        }
        Ok(())
    };
    let result = tokio::select! {
        result=timeout(Duration::from_secs(900),run)=>match result {
            Ok(r)=>r,Err(_)=>Err("Tempo limite de 15 minutos; confira o processo antes de repetir.".into())
        },
        _=crate::process::cancelled(&mut cancel)=>Err("Execução cancelada pelo usuário.".into()),
    };
    if result.is_err() {
        crate::process::terminate(&mut child).await;
    }
    result
}
#[cfg(test)]
mod log_tests {
    use super::*;
    #[test]
    fn claude_emits_actions_not_repeated_system_messages() {
        let mut done = false;
        let mut failed = false;
        assert!(
            event(
                "claude",
                r#"{"type":"system","subtype":"hook_progress"}"#,
                &mut done,
                &mut failed
            )
            .is_none()
        );
        assert!(
            event(
                "claude",
                r#"{"type":"system","subtype":"init"}"#,
                &mut done,
                &mut failed
            )
            .unwrap()
            .contains("iniciada")
        );
        let log=event("claude",r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"private"},{"type":"text","text":"Vou criar o arquivo."},{"type":"tool_use","name":"Write","input":{"file_path":"src/main.rs"}}]}}"#,&mut done,&mut failed).unwrap();
        assert!(
            log.contains("Vou criar") && log.contains("src/main.rs") && !log.contains("private")
        );
    }
}
