use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    sync::watch,
};
struct Profile {
    id: String,
    dir: PathBuf,
    kind: &'static str,
    script: String,
}
pub struct Job {
    state: String,
    logs: String,
    port: u16,
    action: String,
    cancel: watch::Sender<bool>,
}
pub type Launches = Arc<Mutex<HashMap<(String, String), Job>>>;
fn regular(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file())
}
fn profiles(root: &Path) -> Vec<Profile> {
    let mut out = Vec::new();
    for sub in ["", "backend", "frontend", "web", "app"] {
        let dir = root.join(sub);
        if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let label = if sub.is_empty() { "root" } else { sub };
        if regular(&dir.join("Cargo.toml"))
            && (regular(&dir.join("src/main.rs"))
                || std::fs::read_to_string(dir.join("Cargo.toml"))
                    .is_ok_and(|s| s.contains("[[bin]]")))
        {
            out.push(Profile {
                id: format!("{label}-rust"),
                dir: dir.clone(),
                kind: "rust",
                script: "cargo run".into(),
            });
        }
        if regular(&dir.join("package.json")) {
            if let Ok(v) = std::fs::read_to_string(dir.join("package.json"))
                .and_then(|s| serde_json::from_str::<Value>(&s).map_err(std::io::Error::other))
            {
                if let Some(script) = ["dev", "start"]
                    .into_iter()
                    .find(|s| v["scripts"][s].is_string())
                {
                    out.push(Profile {
                        id: format!("{label}-node"),
                        dir: dir.clone(),
                        kind: if v["devDependencies"]["vite"].is_string()
                            || v["dependencies"]["vite"].is_string()
                        {
                            "vite"
                        } else {
                            "node"
                        },
                        script: format!("npm run {script}"),
                    });
                }
            }
        }
    }
    out
}
pub fn busy(jobs: &Launches) -> bool {
    jobs.lock().unwrap().values().any(|j| j.state == "running")
}
pub fn forget(jobs: &Launches, id: &str) {
    jobs.lock().unwrap().retain(|(p, _), _| p != id);
}
pub fn status(jobs: &Launches, id: &str, root: &Path) -> Value {
    let map = jobs.lock().unwrap();
    json!({"profiles":profiles(root).iter().map(|p|{
        let job=map.get(&(id.into(),p.id.clone()));
        json!({"id":p.id,"directory":p.dir,"command":p.script,"node":p.kind!="rust","port":job.map(|j|j.port).unwrap_or(if p.kind=="rust"{8080}else{5173}),"state":job.map(|j|j.state.as_str()).unwrap_or("idle"),"logs":job.map(|j|j.logs.as_str()).unwrap_or(""),"action":job.map(|j|j.action.as_str()).unwrap_or("")})
    }).collect::<Vec<_>>()})
}
pub fn stop(jobs: &Launches, id: &str, profile: &str) -> Result<(), String> {
    let map = jobs.lock().unwrap();
    let j = map
        .get(&(id.into(), profile.into()))
        .filter(|j| j.state == "running")
        .ok_or("Nenhum aplicativo ativo.")?;
    j.cancel.send_replace(true);
    Ok(())
}
fn add(jobs: &Launches, key: &(String, String), line: &str) {
    if let Some(j) = jobs.lock().unwrap().get_mut(key) {
        j.logs.push_str(line);
        j.logs.push('\n');
        if j.logs.len() > 48000 {
            let mut n = j.logs.len() - 48000;
            while !j.logs.is_char_boundary(n) {
                n += 1;
            }
            j.logs.drain(..n);
        }
    }
}
pub fn start(
    jobs: &Launches,
    id: &str,
    root: &Path,
    profile: &str,
    port: u16,
    action: &str,
) -> Result<(), String> {
    let p = profiles(root)
        .into_iter()
        .find(|p| p.id == profile)
        .ok_or("Aplicativo não encontrado.")?;
    let key = (id.into(), profile.into());
    let mut map = jobs.lock().unwrap();
    if map.get(&key).is_some_and(|j| j.state == "running") {
        return Err("Aplicativo já em execução.".into());
    }
    let mut cmd = Command::new(if p.kind == "rust" { "cargo" } else { "npm" });
    match action {
        "start" => {
            if std::net::TcpListener::bind(("127.0.0.1", port)).is_err() {
                return Err("Porta ocupada. Escolha outra.".into());
            }
            if p.kind == "rust" {
                cmd.arg("run");
            } else {
                cmd.args(["run", p.script.split_whitespace().last().unwrap()]);
                if p.kind == "vite" {
                    cmd.args([
                        "--",
                        "--host",
                        "127.0.0.1",
                        "--port",
                        &port.to_string(),
                        "--strictPort",
                    ]);
                }
            }
        }
        "install" if p.kind != "rust" => {
            cmd.arg("install");
        }
        _ => return Err("Ação inválida.".into()),
    }
    crate::process::isolate(&mut cmd);
    let mut child = cmd
        .current_dir(&p.dir)
        .env("PORT", port.to_string())
        .env("HOST", "127.0.0.1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let (tx, mut rx) = watch::channel(false);
    map.insert(
        key.clone(),
        Job {
            state: "running".into(),
            logs: format!(
                "Iniciando {} em {}\n",
                if action == "install" {
                    "npm install"
                } else {
                    &p.script
                },
                p.dir.display()
            ),
            port,
            action: action.into(),
            cancel: tx,
        },
    );
    drop(map);
    let jobs = jobs.clone();
    tokio::spawn(async move {
        let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut stderr = BufReader::new(child.stderr.take().unwrap()).lines();
        let mut a = false;
        let mut b = false;
        let state = tokio::select! {
            _=crate::process::cancelled(&mut rx)=>{crate::process::terminate(&mut child).await;"stopped"},
            state=async{
                while !a||!b{
                    tokio::select!{
                        r=stdout.next_line(),if !a=>match r{Ok(Some(s))=>add(&jobs,&key,&s),_=>a=true},
                        r=stderr.next_line(),if !b=>match r{Ok(Some(s))=>add(&jobs,&key,&s),_=>b=true},
                    }
                }
                match child.wait().await{Ok(s) if s.success()=>"completed",_=>"failed"}
            }=>state
        };
        add(&jobs, &key, &format!("Processo finalizado: {state}"));
        if let Some(j) = jobs.lock().unwrap().get_mut(&key) {
            j.state = state.into();
        }
    });
    Ok(())
}
