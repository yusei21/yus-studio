mod runtime;
mod store;
mod workflow;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use runtime::Runtime;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use store::{Store, Task};

#[derive(Clone)]
struct App {
    store: Arc<Mutex<Store>>,
    runtime: Runtime,
    actions: Arc<tokio::sync::Mutex<()>>,
}
struct Error(StatusCode, String);
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error":self.1}))).into_response()
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("SQLite: {e}");
        Self(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Erro no banco de dados.".into(),
        )
    }
}
fn bad(message: &str) -> Error {
    Error(StatusCode::BAD_REQUEST, message.into())
}
fn conflict(message: &str) -> Error {
    Error(StatusCode::CONFLICT, message.into())
}
fn missing() -> Error {
    Error(StatusCode::NOT_FOUND, "Não encontrado.".into())
}
fn runtime_error(e: String) -> Error {
    Error(StatusCode::BAD_GATEWAY, e.chars().take(2000).collect())
}
type Api = Result<Json<Value>, Error>;
impl App {
    fn db(&self) -> Result<std::sync::MutexGuard<'_, Store>, Error> {
        self.store.lock().map_err(|_| {
            Error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Banco indisponível.".into(),
            )
        })
    }
    fn task(&self, id: &str) -> Result<Task, Error> {
        self.db()?.task(id)?.ok_or_else(missing)
    }
}
async fn secure(req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let allowed = host == "localhost"
        || host == "127.0.0.1"
        || host
            .strip_prefix("localhost:")
            .or_else(|| host.strip_prefix("127.0.0.1:"))
            .is_some_and(|p| p.parse::<u16>().is_ok());
    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok());
    if !allowed || origin.is_some_and(|o| o != format!("http://{host}")) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Acesso restrito ao ambiente local."})),
        )
            .into_response();
    }
    let mut r = next.run(req).await;
    let headers = r.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(header::CONTENT_SECURITY_POLICY,HeaderValue::from_static("default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; object-src 'none'; frame-ancestors 'none'; base-uri 'none'"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}
async fn index() -> Html<&'static str> {
    Html(include_str!("../public/index.html"))
}
async fn js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../public/app.js"),
    )
}
async fn css() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../public/style.css"),
    )
}
async fn catalog() -> Json<Value> {
    Json(workflow::catalog())
}
async fn config(State(app): State<App>) -> Json<Value> {
    Json(json!({"runtime":app.runtime.configured()}))
}
async fn projects(State(app): State<App>) -> Api {
    Ok(Json(json!(app.db()?.projects()?)))
}
#[derive(Deserialize)]
struct NewProject {
    name: String,
    brief: String,
    #[serde(default)]
    workspace: String,
}
fn validate(v: String, max: usize, required: bool) -> Result<String, Error> {
    let v = v.trim();
    if v.chars().count() > max || (required && v.is_empty()) || v.contains('\0') {
        return Err(bad("Campo vazio ou muito longo."));
    }
    Ok(v.into())
}
async fn create(
    State(app): State<App>,
    Json(b): Json<NewProject>,
) -> Result<impl IntoResponse, Error> {
    let p = app.db()?.create(
        validate(b.name, 100, true)?,
        validate(b.brief, 4000, true)?,
        validate(b.workspace, 500, false)?,
    )?;
    Ok((StatusCode::CREATED, Json(p)))
}
async fn project(State(app): State<App>, Path(id): Path<String>) -> Api {
    let db = app.db()?;
    let p = db.project(&id)?.ok_or_else(missing)?;
    Ok(Json(
        json!({"project":p,"tasks":db.tasks(&id)?,"activity":db.activity(&id)?}),
    ))
}
async fn action(
    State(app): State<App>,
    Path((id, verb)): Path<(String, String)>,
    Json(_): Json<Value>,
) -> Api {
    // Serialize mutations, including the asynchronous runtime invocation.
    let _guard = app.actions.lock().await;
    let t = app.task(&id)?;
    let (p, unlocked) = {
        let db = app.db()?;
        (
            db.project(&t.project_id)?.ok_or_else(missing)?,
            db.previous_approved(&t)?,
        )
    };
    match verb.as_str() {
        "launch" => {
            if !app.runtime.configured() {
                return Err(conflict("Runtime não configurado."));
            }
            if !unlocked || !matches!(t.state.as_str(), "pending" | "stopped") {
                return Err(conflict("Aprovação anterior ou estado da tarefa inválido."));
            }
            app.db()?
                .set(&t, "launching", "Iniciando sessão...", None, None)?;
            match app.runtime.launch(&p, &t).await {
                Ok((session, output)) => app.db()?.set(
                    &t,
                    "session",
                    &output,
                    Some(&session),
                    Some("Sessão iniciada"),
                )?,
                Err(e) => {
                    app.db()?
                        .set(&t, "uncertain", &e, None, Some("Início não confirmado"))?;
                    return Err(runtime_error("Início não confirmado. Veja os detalhes e verifique o terminal antes de tentar novamente.".into()));
                }
            }
        }
        "refresh" | "stop" => {
            if t.state != "session" {
                return Err(conflict("Nenhuma sessão vinculada disponível."));
            }
            let session = t
                .session_id
                .as_deref()
                .ok_or_else(|| conflict("ID da sessão indisponível."))?;
            let output = if verb == "refresh" {
                app.runtime.status(&p, session).await
            } else {
                app.runtime.stop(&p, session).await
            }
            .map_err(runtime_error)?;
            let (state, event) = if verb == "refresh" {
                ("session", None)
            } else {
                ("stopped", Some("Sessão interrompida"))
            };
            app.db()?.set(&t, state, &output, Some(session), event)?;
        }
        "approve" => {
            if !unlocked || !matches!(t.state.as_str(), "pending" | "session" | "stopped") {
                return Err(conflict(
                    "Aprove as etapas anteriores primeiro ou verifique o estado da sessão.",
                ));
            }
            app.db()?.set(
                &t,
                "approved",
                &t.output,
                t.session_id.as_deref(),
                Some("Aprovação manual"),
            )?;
        }
        "reset" => {
            if t.state != "uncertain" {
                return Err(conflict(
                    "Somente inícios não confirmados podem ser redefinidos.",
                ));
            }
            app.db()?.set(
                &t,
                "pending",
                "Operador confirmou que não existe sessão em execução.",
                None,
                Some("Reinício autorizado"),
            )?;
        }
        _ => return Err(missing()),
    }
    Ok(Json(json!(app.task(&id)?)))
}
fn router(app: App) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/app.js", get(js))
        .route("/style.css", get(css))
        .route("/api/config", get(config))
        .route("/api/catalog", get(catalog))
        .route("/api/projects", get(projects).post(create))
        .route("/api/projects/{id}", get(project))
        .route("/api/tasks/{id}/{verb}", post(action))
        .layer(DefaultBodyLimit::max(32_000))
        .layer(middleware::from_fn(secure))
        .with_state(app)
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = std::env::var("STUDIO_DB").unwrap_or_else(|_| "data/studio.sqlite".into());
    if let Some(parent) = std::path::Path::new(&file)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
    }
    let runtime = Runtime {
        binary: std::env::var_os("YUS_BINARY").map(PathBuf::from),
        root: std::env::var_os("YUS_WORKSPACE_ROOT").map(PathBuf::from),
    };
    let configured = runtime.configured();
    let app = App {
        store: Arc::new(Mutex::new(Store::open(&file)?)),
        runtime,
        actions: Arc::new(tokio::sync::Mutex::new(())),
    };
    let port = std::env::var("PORT")
        .unwrap_or_else(|_| "4173".into())
        .parse::<u16>()?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    println!(
        "YUS Studio: http://127.0.0.1:{} · runtime {}",
        listener.local_addr()?.port(),
        if configured {
            "configurado"
        } else {
            "não configurado"
        }
    );
    axum::serve(listener, router(app)).await?;
    Ok(())
}

#[cfg(test)]
mod api_tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use tower::ServiceExt;

    async fn send(
        app: &Router,
        method: &str,
        path: &str,
        body: Value,
        origin: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder()
            .method(method)
            .uri(path)
            .header("host", "127.0.0.1:4173")
            .header("content-type", "application/json");
        if let Some(origin) = origin {
            req = req.header("origin", origin);
        }
        let response = app
            .clone()
            .oneshot(req.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let code = response.status();
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        (code, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn validates_requests_and_enforces_order() {
        let app = router(App {
            store: Arc::new(Mutex::new(Store::open(":memory:").unwrap())),
            runtime: Runtime::default(),
            actions: Arc::new(tokio::sync::Mutex::new(())),
        });
        assert_eq!(
            send(
                &app,
                "POST",
                "/api/projects",
                json!({"name":"", "brief":"Build"}),
                None
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            send(
                &app,
                "POST",
                "/api/projects",
                json!({"name":"X", "brief":"Build"}),
                Some("https://evil.example")
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        let (code, p) = send(
            &app,
            "POST",
            "/api/projects",
            json!({"name":"X", "brief":"Build"}),
            None,
        )
        .await;
        assert_eq!(code, StatusCode::CREATED);
        let path = format!("/api/projects/{}", p["id"].as_str().unwrap());
        let (_, project) = send(&app, "GET", &path, json!(null), None).await;
        assert_eq!(project["tasks"].as_array().unwrap().len(), 6);
        let first = project["tasks"][0]["id"].as_str().unwrap();
        let second = project["tasks"][1]["id"].as_str().unwrap();
        assert_eq!(
            send(
                &app,
                "POST",
                &format!("/api/tasks/{second}/approve"),
                json!({}),
                None
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
        assert_eq!(
            send(
                &app,
                "POST",
                &format!("/api/tasks/{first}/launch"),
                json!({}),
                None
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
        assert_eq!(
            send(
                &app,
                "POST",
                &format!("/api/tasks/{first}/approve"),
                json!({}),
                None
            )
            .await
            .1["state"],
            "approved"
        );
        assert_eq!(
            send(
                &app,
                "POST",
                &format!("/api/tasks/{second}/approve"),
                json!({}),
                None
            )
            .await
            .1["state"],
            "approved"
        );
        let (_, list) = send(&app, "GET", "/api/projects", json!(null), None).await;
        assert_eq!(list[0]["approved"], 2);
    }
}
