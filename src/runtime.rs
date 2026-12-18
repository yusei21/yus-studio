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
}
impl Runtime {
    pub fn configured(&self) -> bool {
        self.binary.is_some() && self.root.is_some()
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
                    "claude",
                    "--worktree",
                ],
            )
            .await?;
        let id=output.lines().find_map(|l|l.trim().strip_prefix("Session started: ")).map(str::trim).filter(|id|valid_id(id))
            .ok_or("O runtime não retornou um ID de sessão reconhecível. Consulte suas sessões no terminal.")?.to_owned();
        Ok((id, output))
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
        };
        assert!(runtime.workspace(".").is_ok());
        assert!(runtime.workspace("..").is_err());
        assert!(runtime.workspace("/").is_err());
    }
}
