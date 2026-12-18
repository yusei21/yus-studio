use crate::store::{Project, Task};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{process::Command, time::timeout};

#[derive(Clone, Default)]
pub struct Runtime {
    pub binary: Option<PathBuf>,
    pub root: Option<PathBuf>,
    pub ollama_model: Option<String>,
    pub ollama_port: Option<u16>,
}
impl Runtime {
    pub fn configured(&self) -> bool {
        self.binary.is_some() && self.root.is_some()
    }
    pub fn available(&self, provider: &str) -> bool {
        match provider {
            "claude" | "codex" => self.configured(),
            "ollama" => self.ollama_model.as_deref().is_some_and(valid_model),
            _ => false,
        }
    }
    fn workspace(&self, relative: &str) -> Result<PathBuf, String> {
        let root = self
            .root
            .as_ref()
            .ok_or("Configure YUS_WORKSPACE_ROOT.")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if relative.is_empty() || Path::new(relative).is_absolute() {
            return Err("Informe um diretório relativo de projeto.".into());
        }
        let cwd = root
            .join(relative)
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !cwd.starts_with(&root) || !cwd.is_dir() {
            return Err("Diretório fora da pasta permitida ou inválido.".into());
        }
        Ok(cwd)
    }
    async fn run(binary: &Path, cwd: &Path, args: &[&str]) -> Result<String, String> {
        let mut cmd = Command::new(binary);
        cmd.current_dir(cwd).args(args).kill_on_drop(true);
        let result = timeout(Duration::from_secs(45), cmd.output())
            .await
            .map_err(|_| "Tempo limite do runtime excedido.")?
            .map_err(|e| e.to_string())?;
        let format = |bytes: &[u8]| {
            String::from_utf8_lossy(bytes)
                .chars()
                .take(24000)
                .collect::<String>()
        };
        if !result.status.success() {
            return Err(format(&result.stderr));
        }
        Ok(format(&result.stdout))
    }
    async fn call(&self, project: &Project, args: &[&str]) -> Result<String, String> {
        let binary = self.binary.as_ref().ok_or("Configure YUS_BINARY.")?;
        let cwd = self.workspace(&project.workspace)?;
        Self::run(binary, &cwd, args).await
    }
    pub async fn launch(&self, p: &Project, t: &Task) -> Result<(String, String), String> {
        if !matches!(t.provider.as_str(), "claude" | "codex") {
            return Err("Provedor de sessão inválido.".into());
        }
        let cwd = self.workspace(&p.workspace)?;
        let inside = Self::run(
            Path::new("git"),
            &cwd,
            &["rev-parse", "--is-inside-work-tree"],
        )
        .await?;
        if inside.trim() != "true" {
            return Err("O projeto precisa ser um repositório Git.".into());
        }
        let output = self
            .call(
                p,
                &[
                    "start",
                    "--task",
                    &t.prompt,
                    "--agent",
                    &t.provider,
                    "--worktree",
                ],
            )
            .await?;
        let id=output.lines().find_map(|l|l.trim().strip_prefix("Session started: ")).map(str::trim).filter(|id|valid_id(id))
            .ok_or("O runtime não retornou um ID de sessão reconhecível. Consulte suas sessões no terminal.")?.to_owned();
        Ok((id, output))
    }
    pub async fn generate(&self, model: &str, prompt: &str) -> Result<String, String> {
        if !valid_model(model) {
            return Err("Modelo Ollama inválido. Configure um modelo local.".into());
        }
        let endpoint = format!(
            "http://127.0.0.1:{}/api/generate",
            self.ollama_port.unwrap_or(11434)
        );
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(300))
            .build()
            .map_err(|e| e.to_string())?;
        let response = client.post(endpoint).json(&serde_json::json!({"model": model, "prompt": format!("Modo somente texto: você não possui acesso aos arquivos, ferramentas ou skills reais do projeto. Forneça uma proposta ou revisão conceitual; não afirme ter editado arquivos ou executado testes.\n\n{prompt}"), "stream": false, "options": {"num_predict": 4096}}))
            .send().await.map_err(|e| format!("Ollama indisponível ou tempo excedido: {e}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "Ollama respondeu HTTP {}. Confira se o servidor está ativo e se o modelo foi baixado.",
                response.status()
            ));
        }
        let value: serde_json::Value = response
            .json()
            .await
            .map_err(|_| "Resposta Ollama inválida.")?;
        if value["done"].as_bool() != Some(true) {
            return Err("Ollama não confirmou a conclusão.".into());
        }
        let result = value["response"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("Ollama retornou resposta vazia.")?;
        Ok(result.chars().take(24000).collect())
    }
    pub async fn status(&self, p: &Project, id: &str) -> Result<String, String> {
        if !valid_id(id) {
            return Err("ID de sessão inválido.".into());
        }
        self.call(p, &["status", id]).await
    }
    pub async fn stop(&self, p: &Project, id: &str) -> Result<String, String> {
        if !valid_id(id) {
            return Err("ID de sessão inválido.".into());
        }
        self.call(p, &["stop", id]).await
    }
}
fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 160
        && model
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.:/".contains(&c))
        && !model.to_ascii_lowercase().contains("cloud")
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_id_is_not_an_option() {
        assert!(valid_id("abc-123"));
        assert!(!valid_id("--help"));
        assert!(!valid_id("x; ls"));
    }
    #[test]
    fn workspace_rejects_escape() {
        let runtime = Runtime {
            binary: Some("yus".into()),
            root: Some(std::env::current_dir().unwrap()),
            ..Runtime::default()
        };
        assert!(runtime.workspace(".").is_ok());
        assert!(runtime.workspace("..").is_err());
        assert!(runtime.workspace("/").is_err());
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn codex_launch_passes_harness_to_yus_without_shell() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("studio-codex-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let repo = root.join("repo");
        std::fs::create_dir(&repo).unwrap();
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q"])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        let fake = root.join("yus");
        std::fs::write(&fake, r#"#!/bin/sh
[ "$1" = start ] && [ "$2" = --task ] && [ "$4" = --agent ] && [ "$5" = codex ] && [ "$6" = --worktree ] || exit 2
printf 'Session started: fake-codex-123\n'
"#).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut store = crate::store::Store::open(":memory:").unwrap();
        let p = store
            .create("Test".into(), "API Rust".into(), "repo".into())
            .unwrap();
        let t = store.tasks(&p.id).unwrap().remove(0);
        store.select_provider(&t, "codex").unwrap();
        let selected = store.task(&t.id).unwrap().unwrap();
        let runtime = Runtime {
            binary: Some(fake),
            root: Some(root.clone()),
            ..Runtime::default()
        };
        let result = runtime.launch(&p, &selected).await;
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(result.unwrap().0, "fake-codex-123");
    }
}
