use crate::workflow;
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

fn now() -> String {
    Utc::now().to_rfc3339()
}
#[derive(Serialize, Clone)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub brief: String,
    pub workspace: String,
    pub created_at: String,
}
#[derive(Serialize, Clone)]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub agent: String,
    pub objective: String,
    pub prompt: String,
    pub skills: Vec<String>,
    pub position: i64,
    pub state: String,
    pub session_id: Option<String>,
    pub output: String,
    pub updated_at: String,
    pub provider: String,
    pub model: Option<String>,
    pub verified: bool,
    pub run_id: Option<String>,
}
pub struct Store {
    conn: Connection,
}
fn project_row(r: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: r.get(0)?,
        name: r.get(1)?,
        brief: r.get(2)?,
        workspace: r.get(3)?,
        created_at: r.get(4)?,
    })
}
fn task_row(r: &Row<'_>) -> rusqlite::Result<Task> {
    let raw: String = r.get(6)?;
    let skills = serde_json::from_str(&raw).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(6, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(Task {
        id: r.get(0)?,
        project_id: r.get(1)?,
        title: r.get(2)?,
        agent: r.get(3)?,
        objective: r.get(4)?,
        prompt: r.get(5)?,
        skills,
        position: r.get(7)?,
        state: r.get(8)?,
        session_id: r.get(9)?,
        output: r.get(10)?,
        updated_at: r.get(11)?,
        provider: r.get(12)?,
        model: r.get(13)?,
        verified: r.get(14)?,
        run_id: r.get(15)?,
    })
}
impl Store {
    pub fn open(path: &str) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS projects(id TEXT PRIMARY KEY,name TEXT NOT NULL,brief TEXT NOT NULL,workspace TEXT NOT NULL,created_at TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS tasks(id TEXT PRIMARY KEY,project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,title TEXT NOT NULL,agent TEXT NOT NULL,objective TEXT NOT NULL,prompt TEXT NOT NULL,skills TEXT NOT NULL,position INTEGER NOT NULL,state TEXT NOT NULL DEFAULT 'pending',session_id TEXT,output TEXT NOT NULL DEFAULT '',updated_at TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS activity(id INTEGER PRIMARY KEY,project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,message TEXT NOT NULL,created_at TEXT NOT NULL);
")?;
        // Migrate databases from 0.1 without losing projects or existing Claude sessions.
        let columns: Vec<String> = conn
            .prepare("PRAGMA table_info(tasks)")?
            .query_map([], |r| r.get(1))?
            .collect::<rusqlite::Result<_>>()?;
        if !columns.iter().any(|c| c == "provider") {
            conn.execute(
                "ALTER TABLE tasks ADD COLUMN provider TEXT NOT NULL DEFAULT 'claude'",
                [],
            )?;
        }
        if !columns.iter().any(|c| c == "model") {
            conn.execute("ALTER TABLE tasks ADD COLUMN model TEXT", [])?;
        }
        if !columns.iter().any(|c| c == "verified") {
            conn.execute(
                "ALTER TABLE tasks ADD COLUMN verified INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        if !columns.iter().any(|c| c == "run_id") {
            conn.execute("ALTER TABLE tasks ADD COLUMN run_id TEXT", [])?;
        }
        conn.execute(
            "UPDATE tasks SET state='uncertain' WHERE state IN ('launching','running')",
            [],
        )?;
        Ok(Self { conn })
    }
    pub fn create(
        &mut self,
        name: String,
        brief: String,
        workspace: String,
    ) -> rusqlite::Result<Project> {
        let p = Project {
            id: Uuid::new_v4().to_string(),
            name,
            brief,
            workspace,
            created_at: now(),
        };
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO projects VALUES (?,?,?,?,?)",
            params![p.id, p.name, p.brief, p.workspace, p.created_at],
        )?;
        for (position, s) in workflow::plan().iter().enumerate() {
            tx.execute("INSERT INTO tasks(id,project_id,title,agent,objective,prompt,skills,position,updated_at) VALUES (?,?,?,?,?,?,?,?,?)",
                params![Uuid::new_v4().to_string(),p.id,s.title,s.agent,s.objective,workflow::prompt(&p.brief,s),serde_json::to_string(&s.skills).unwrap(),position as i64,now()])?;
        }
        tx.execute(
            "INSERT INTO activity(project_id,message,created_at) VALUES (?,?,?)",
            params![p.id, "Projeto criado · plano com 6 etapas", now()],
        )?;
        tx.commit()?;
        Ok(p)
    }
    pub fn projects(&self) -> rusqlite::Result<Vec<Value>> {
        self.conn.prepare("SELECT projects.*, (SELECT COUNT(*) FROM tasks WHERE project_id=projects.id AND state='approved' AND verified=1) FROM projects ORDER BY created_at DESC")?.query_map([],|r|{
            let p=project_row(r)?;let approved:i64=r.get(5)?;
            Ok(json!({"id":p.id,"name":p.name,"brief":p.brief,"workspace":p.workspace,"created_at":p.created_at,"approved":approved}))
        })?.collect()
    }
    pub fn project(&self, id: &str) -> rusqlite::Result<Option<Project>> {
        self.conn
            .query_row("SELECT * FROM projects WHERE id=?", [id], project_row)
            .optional()
    }
    pub fn task(&self, id: &str) -> rusqlite::Result<Option<Task>> {
        self.conn
            .query_row("SELECT id,project_id,title,agent,objective,prompt,skills,position,state,session_id,output,updated_at,provider,model,verified,run_id FROM tasks WHERE id=?", [id], task_row)
            .optional()
    }
    pub fn tasks(&self, id: &str) -> rusqlite::Result<Vec<Task>> {
        self.conn
            .prepare("SELECT id,project_id,title,agent,objective,prompt,skills,position,state,session_id,output,updated_at,provider,model,verified,run_id FROM tasks WHERE project_id=? ORDER BY position")?
            .query_map([id], task_row)?
            .collect()
    }
    pub fn activity(&self, id: &str) -> rusqlite::Result<Vec<Value>> {
        self.conn.prepare("SELECT id,message,created_at FROM activity WHERE project_id=? ORDER BY id DESC LIMIT 100")?.query_map([id],|r| {
            Ok(json!({"id":r.get::<_,i64>(0)?,"message":r.get::<_,String>(1)?,"created_at":r.get::<_,String>(2)?}))
        })?.collect()
    }
    pub fn previous_approved(&self, t: &Task) -> rusqlite::Result<bool> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE project_id=? AND position<? AND NOT (verified=1 AND state IN ('generated','approved'))",
            params![t.project_id, t.position],
            |r| r.get(0),
        )?;
        Ok(n == 0)
    }
    pub fn select_provider(&mut self, t: &Task, provider: &str) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("UPDATE tasks SET provider=?,model=NULL,session_id=NULL,output='',state='pending',verified=0,run_id=NULL,updated_at=? WHERE id=?", params![provider,now(),t.id])?;
        tx.execute(
            "INSERT INTO activity(project_id,message,created_at) VALUES (?,?,?)",
            params![
                t.project_id,
                format!("Provedor selecionado: {provider} · {}", t.title),
                now()
            ],
        )?;
        tx.commit()
    }
    pub fn edit_project(
        &mut self,
        p: &Project,
        name: &str,
        brief: &str,
        workspace: &str,
    ) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE projects SET name=?,brief=?,workspace=? WHERE id=?",
            params![name, brief, workspace, p.id],
        )?;
        if brief != p.brief || workspace != p.workspace {
            for (i, step) in workflow::plan().iter().enumerate() {
                tx.execute("UPDATE tasks SET prompt=?,state='pending',verified=0,session_id=NULL,model=NULL,run_id=NULL,output='',updated_at=? WHERE project_id=? AND position=?",params![workflow::prompt(brief,step),now(),p.id,i as i64])?;
            }
        }
        tx.execute(
            "INSERT INTO activity(project_id,message,created_at) VALUES (?,?,?)",
            params![p.id, "Projeto editado", now()],
        )?;
        tx.commit()
    }
    pub fn delete_project(&mut self, id: &str) -> rusqlite::Result<()> {
        // Explicit deletes also support legacy databases without CASCADE.
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM tasks WHERE project_id=?", [id])?;
        tx.execute("DELETE FROM activity WHERE project_id=?", [id])?;
        tx.execute("DELETE FROM projects WHERE id=?", [id])?;
        tx.commit()
    }
    pub fn cancel_run(&mut self, t: &Task) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("UPDATE tasks SET state='stopped',verified=0,output=substr(output || char(10) || 'Execução cancelada. Revise alterações parciais.', -48000),updated_at=? WHERE id=? AND state='running'",params![now(),t.id])?;
        tx.execute(
            "INSERT INTO activity(project_id,message,created_at) VALUES (?,?,?)",
            params![
                t.project_id,
                format!("Execução cancelada: {}", t.title),
                now()
            ],
        )?;
        tx.commit()
    }
    pub fn set_workspace(&self, id: &str, path: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE projects SET workspace=? WHERE id=?",
            params![path, id],
        )?;
        Ok(())
    }
    pub fn start_run(&self, t: &Task, model: Option<&str>) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE tasks SET state='running',run_id=?,verified=0,model=?,session_id=NULL,output='',updated_at=? WHERE id=?",params![Uuid::new_v4().to_string(),model,now(),t.id])?;
        Ok(())
    }
    pub fn append_log(&self, id: &str, line: &str) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE tasks SET output=substr(output || ? || char(10), -48000),updated_at=? WHERE id=? AND state='running'",params![line,now(),id])?;
        Ok(())
    }
    pub fn finish_run(&mut self, t: &Task, success: bool, summary: &str) -> rusqlite::Result<()> {
        let state = if success { "generated" } else { "failed" };
        let tx = self.conn.transaction()?;
        tx.execute("UPDATE tasks SET state=?,verified=?,output=substr(output || char(10) || ?, -48000),updated_at=? WHERE id=? AND state='running'",params![state,success,summary,now(),t.id])?;
        tx.execute(
            "INSERT INTO activity(project_id,message,created_at) VALUES (?,?,?)",
            params![
                t.project_id,
                format!(
                    "{} · {}",
                    if success {
                        "Execução concluída; revisão pendente"
                    } else {
                        "Execução falhou"
                    },
                    t.title
                ),
                now()
            ],
        )?;
        tx.commit()
    }
    pub fn reopen_from(&mut self, t: &Task) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("UPDATE tasks SET state='pending',verified=0,session_id=NULL,model=NULL,run_id=NULL,output='',updated_at=? WHERE project_id=? AND position>=?",params![now(),t.project_id,t.position])?;
        tx.execute(
            "INSERT INTO activity(project_id,message,created_at) VALUES (?,?,?)",
            params![
                t.project_id,
                format!("Etapas reabertas a partir de {}", t.title),
                now()
            ],
        )?;
        tx.commit()
    }
    pub fn event(&self, project: &str, message: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO activity(project_id,message,created_at) VALUES (?,?,?)",
            params![project, message, now()],
        )?;
        Ok(())
    }
    pub fn set(
        &mut self,
        t: &Task,
        state: &str,
        output: &str,
        session: Option<&str>,
        event: Option<&str>,
    ) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE tasks SET state=?,output=?,session_id=?,updated_at=? WHERE id=?",
            params![state, output, session, now(), t.id],
        )?;
        if let Some(message) = event {
            tx.execute(
                "INSERT INTO activity(project_id,message,created_at) VALUES (?,?,?)",
                params![t.project_id, format!("{message} · {}", t.title), now()],
            )?;
        }
        tx.commit()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn project_workflow_persists_and_gates() {
        let mut s = Store::open(":memory:").unwrap();
        let p = s
            .create("Rust API".into(), "Uma API".into(), "api".into())
            .unwrap();
        let t = s.tasks(&p.id).unwrap();
        assert_eq!(t.len(), 6);
        assert!(s.previous_approved(&t[0]).unwrap());
        assert!(!s.previous_approved(&t[1]).unwrap());
        s.start_run(&t[0], None).unwrap();
        s.finish_run(&t[0], true, "resultado").unwrap();
        s.set(&t[0], "approved", "", None, Some("Aprovação manual"))
            .unwrap();
        assert!(s.previous_approved(&t[1]).unwrap());
        assert_eq!(s.projects().unwrap()[0]["approved"], 1);
        assert_eq!(s.activity(&p.id).unwrap().len(), 3);
    }
    #[test]
    fn migrates_legacy_task_without_losing_session() {
        let path = std::env::temp_dir().join(format!("studio-migration-{}.sqlite", Uuid::new_v4()));
        let legacy = Connection::open(&path).unwrap();
        legacy.execute_batch("CREATE TABLE projects(id TEXT PRIMARY KEY,name TEXT NOT NULL,brief TEXT NOT NULL,workspace TEXT NOT NULL,created_at TEXT NOT NULL);
            CREATE TABLE tasks(id TEXT PRIMARY KEY,project_id TEXT NOT NULL REFERENCES projects(id),title TEXT NOT NULL,agent TEXT NOT NULL,objective TEXT NOT NULL,prompt TEXT NOT NULL,skills TEXT NOT NULL,position INTEGER NOT NULL,state TEXT NOT NULL DEFAULT 'pending',session_id TEXT,output TEXT NOT NULL DEFAULT '',updated_at TEXT NOT NULL);
            INSERT INTO projects VALUES('p','Legacy','Brief','repo','2026-01-01');
            INSERT INTO tasks VALUES('t','p','Task','planner','Objective','Prompt','[]',0,'session','legacy-id','legacy output','2026-01-01');").unwrap();
        drop(legacy);
        let migrated = Store::open(path.to_str().unwrap()).unwrap();
        let t = migrated.task("t").unwrap().unwrap();
        assert_eq!(t.provider, "claude");
        assert_eq!(t.session_id.as_deref(), Some("legacy-id"));
        assert_eq!(t.output, "legacy output");
        assert!(t.model.is_none());
        drop(migrated);
        std::fs::remove_file(path).unwrap();
    }
}
