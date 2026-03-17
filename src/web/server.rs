use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{delete, get, patch, post},
    Json, Router,
};
use futures_util::stream::StreamExt;
use futures_util::sink::SinkExt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::ServeDir;

use crate::bd;

#[derive(Clone)]
pub struct AppState {
    pub dir: Arc<String>,
    pub tx: broadcast::Sender<String>,
}

fn internal_error(e: anyhow::Error) -> (StatusCode, Json<ErrorResponse>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(ErrorResponse {
            error: e.to_string(),
        }),
    )
}

#[derive(Serialize)]
pub struct ErrorResponse {
    pub error: String,
}

pub async fn run(port: u16, dir: String) -> anyhow::Result<()> {
    let (tx, _) = broadcast::channel(64);
    let tx_clone = tx.clone();
    let dir_clone = dir.clone();
    tokio::spawn(run_poller(Arc::new(dir_clone), tx_clone));

    let state = AppState {
        dir: Arc::new(dir),
        tx,
    };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let api = Router::new()
        .route("/tasks", get(get_tasks))
        .route("/tasks/ready", get(get_tasks_ready))
        .route("/tasks/blocked", get(get_tasks_blocked))
        .route("/tasks/{id}", get(get_task))
        .route("/tasks/{id}/labels", post(post_label))
        .route("/tasks/{id}/labels/{label}", delete(delete_label))
        .route("/tasks/{id}/comments", get(get_comments).post(post_comment))
        .route("/tasks/{id}/deps", get(list_deps).post(add_dep))
        .route("/tasks/{id}/deps/tree", get(get_dep_tree))
        .route("/tasks/{id}/deps/{dep_id}", delete(remove_dep))
        .route("/deps/cycles", get(get_dep_cycles))
        .route("/search", get(search))
        .route("/query", get(query))
        .route("/labels", get(get_labels))
        // Graph
        .route("/graph", get(get_graph_all))
        .route("/graph/{id}", get(get_graph_centered))
        // CRUD
        .route("/tasks", post(create_task))
        .route("/tasks/{id}", patch(update_task))
        .route("/tasks/{id}/claim", post(claim_task))
        .route("/tasks/{id}/close", post(close_task))
        .route("/tasks/{id}/reopen", post(reopen_task))
        // Stats & epics
        .route("/stats", get(get_stats))
        .route("/stats/counts", get(get_counts))
        .route("/epics", get(get_epics))
        // Critical path engine (ramiel-7ml)
        .route("/tasks/ranked", get(get_tasks_ranked))
        .route("/bottlenecks", get(get_bottlenecks))
        .route("/critical-path", get(get_critical_path))
        // Stale issues & triage (ramiel-pjd.3)
        .route("/tasks/stale", get(get_tasks_stale))
        .route("/triage", get(get_triage))
        // Velocity analytics (ramiel-26d)
        .route("/velocity", get(get_velocity))
        .route("/velocity/history", get(get_velocity_history))
        .route("/epics/burndown", get(get_epics_burndown));

    let app = Router::new()
        .route("/ws", get(ws_handler))
        .nest("/api", api)
        .fallback_service(ServeDir::new("static").append_index_html_on_directories(true))
        .layer(cors)
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", port)).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

// --- WebSocket handler ---

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(|socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: AppState) {
    let mut rx = state.tx.subscribe();
    let (mut sender, mut _receiver) = socket.split();
    loop {
        match rx.recv().await {
            Ok(msg) => {
                let text_msg = Message::Text(msg.into());
                if sender.send(text_msg).await.is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

// --- Background polling task ---

async fn run_poller(dir: Arc<String>, tx: broadcast::Sender<String>) {
    let mut prev: HashMap<String, (String, i64)> = HashMap::new();
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        if let Ok(tasks) = bd::list_tasks(&dir, None, None).await {
            let curr: HashMap<String, (String, i64)> = tasks
                .iter()
                .map(|t| (t.id.clone(), (t.status.clone(), t.priority.unwrap_or(3))))
                .collect();
            for (id, (status, prio)) in &curr {
                if let Some((prev_status, prev_prio)) = prev.get(id) {
                    if status != prev_status || prio != prev_prio {
                        let msg_type = if status == "closed" {
                            "task_closed"
                        } else if prev_status == "closed" {
                            "task_reopened"
                        } else {
                            "task_updated"
                        };
                        let _ = tx.send(format!(r#"{{"type":"{}","id":"{}"}}"#, msg_type, id));
                    }
                } else {
                    let _ = tx.send(format!(r#"{{"type":"task_created","id":"{}"}}"#, id));
                }
            }
            prev = curr;
        }
    }
}

// --- Query param structs ---

#[derive(Deserialize)]
pub struct TasksQuery {
    pub status: Option<String>,
    pub label: Option<String>,
}

#[derive(Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
}

// --- Handlers ---

async fn get_tasks(
    State(state): State<AppState>,
    Query(params): Query<TasksQuery>,
) -> impl IntoResponse {
    let dir = state.dir.as_str();
    match bd::list_tasks(
        dir,
        params.status.as_deref(),
        params.label.as_deref(),
    )
    .await
    {
        Ok(tasks) => (StatusCode::OK, Json(serde_json::to_value(tasks).unwrap())).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

async fn get_tasks_ready(State(state): State<AppState>) -> impl IntoResponse {
    match bd::list_ready(state.dir.as_str()).await {
        Ok(tasks) => (StatusCode::OK, Json(serde_json::to_value(tasks).unwrap())).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

async fn get_tasks_blocked(State(state): State<AppState>) -> impl IntoResponse {
    match bd::list_blocked(state.dir.as_str()).await {
        Ok(tasks) => (StatusCode::OK, Json(serde_json::to_value(tasks).unwrap())).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

async fn get_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match bd::get_detail(state.dir.as_str(), &id).await {
        Ok(detail) => {
            (StatusCode::OK, Json(serde_json::to_value(detail).unwrap())).into_response()
        }
        Err(e) => internal_error(e).into_response(),
    }
}

async fn search(
    State(state): State<AppState>,
    Query(params): Query<SearchQuery>,
) -> impl IntoResponse {
    let q = match params.q {
        Some(ref q) if !q.is_empty() => q.clone(),
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error": "missing q parameter"})),
            )
                .into_response();
        }
    };
    match bd::search_tasks(state.dir.as_str(), &q).await {
        Ok(tasks) => (StatusCode::OK, Json(serde_json::to_value(tasks).unwrap())).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

async fn query(
    State(state): State<AppState>,
    Query(params): Query<SearchQuery>,
) -> impl IntoResponse {
    let q = match params.q {
        Some(ref q) if !q.is_empty() => q.clone(),
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error": "missing q parameter"})),
            )
                .into_response();
        }
    };
    match bd::query_tasks(state.dir.as_str(), &q).await {
        Ok(tasks) => (StatusCode::OK, Json(serde_json::to_value(tasks).unwrap())).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

async fn get_labels(State(state): State<AppState>) -> impl IntoResponse {
    match bd::list_labels(state.dir.as_str()).await {
        Ok(labels) => {
            (StatusCode::OK, Json(serde_json::to_value(labels).unwrap())).into_response()
        }
        Err(e) => internal_error(e).into_response(),
    }
}

#[derive(Deserialize)]
pub struct AddLabelBody {
    pub label: String,
}

async fn post_label(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<AddLabelBody>,
) -> impl IntoResponse {
    match bd::add_label(state.dir.as_str(), &id, &body.label).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

async fn delete_label(
    State(state): State<AppState>,
    Path((id, label)): Path<(String, String)>,
) -> impl IntoResponse {
    match bd::remove_label(state.dir.as_str(), &id, &label).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

async fn get_comments(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match bd::get_comments(state.dir.as_str(), &id).await {
        Ok(comments) => {
            (StatusCode::OK, Json(serde_json::to_value(comments).unwrap())).into_response()
        }
        Err(e) => internal_error(e).into_response(),
    }
}

#[derive(Deserialize)]
pub struct AddCommentBody {
    pub body: String,
}

async fn post_comment(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<AddCommentBody>,
) -> impl IntoResponse {
    match bd::add_comment(state.dir.as_str(), &id, &body.body).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

// -- Dependency handlers ---

#[derive(Deserialize)]
pub struct DepListQuery {
    pub direction: Option<String>,
}

#[derive(Deserialize)]
pub struct DepTreeQuery {
    pub direction: Option<String>,
    pub max_depth: Option<u32>,
}

#[derive(Deserialize)]
pub struct GraphQuery {
    pub format: Option<String>,    // "json" | "html" | "dot"  (default: "json")
    pub depth: Option<u32>,        // hops from center (default: 2)
    pub direction: Option<String>, // "up" | "down" | "both"  (default: "both")
}

#[derive(Deserialize)]
pub struct AddDepBody {
    pub target_id: String,
    pub dep_type: String,
}

/// GET /api/tasks/:id/deps?direction=both
async fn list_deps(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(params): Query<DepListQuery>,
) -> impl IntoResponse {
    let direction = params.direction.as_deref().unwrap_or("both");
    match bd::dep_list(state.dir.as_str(), &id, direction).await {
        Ok(v) => (StatusCode::OK, Json(v)).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

/// GET /api/tasks/:id/deps/tree?direction=down&max_depth=5
async fn get_dep_tree(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(params): Query<DepTreeQuery>,
) -> impl IntoResponse {
    let direction = params.direction.as_deref().unwrap_or("down");
    match bd::dep_tree(state.dir.as_str(), &id, direction, params.max_depth).await {
        Ok(v) => (StatusCode::OK, Json(v)).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

/// POST /api/tasks/:id/deps  body: { target_id, dep_type }
async fn add_dep(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<AddDepBody>,
) -> impl IntoResponse {
    match bd::dep_add(state.dir.as_str(), &id, &body.target_id, &body.dep_type).await {
        Ok(()) => (
            StatusCode::CREATED,
            Json(serde_json::json!({
                "ok": true,
                "issue_id": id,
                "target_id": body.target_id,
                "dep_type": body.dep_type
            })),
        )
            .into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

/// DELETE /api/tasks/:id/deps/:dep_id
async fn remove_dep(
    State(state): State<AppState>,
    Path((id, dep_id)): Path<(String, String)>,
) -> impl IntoResponse {
    match bd::dep_remove(state.dir.as_str(), &id, &dep_id).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

/// GET /api/deps/cycles
async fn get_dep_cycles(State(state): State<AppState>) -> impl IntoResponse {
    match bd::dep_cycles(state.dir.as_str()).await {
        Ok(v) => (StatusCode::OK, Json(v)).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

// ── Graph handlers ────────────────────────────────────────────────────────────

fn plain_text(s: String) -> Response {
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], s).into_response()
}

/// GET /api/graph?format=json|html|dot&status=...
async fn get_graph_all(
    State(state): State<AppState>,
    Query(params): Query<GraphQuery>,
) -> impl IntoResponse {
    let format = params.format.as_deref().unwrap_or("json");
    let dir = state.dir.as_str();

    match format {
        "html" => match bd::graph_html(dir, None).await {
            Ok(s) => Html(s).into_response(),
            Err(e) => internal_error(e).into_response(),
        },
        "dot" => match bd::graph_dot(dir, None).await {
            Ok(s) => plain_text(s),
            Err(e) => internal_error(e).into_response(),
        },
        _ => match bd::build_full_graph(dir).await {
            Ok(graph) => (StatusCode::OK, Json(graph)).into_response(),
            Err(e) => internal_error(e).into_response(),
        },
    }
}

/// GET /api/graph/:id?format=json|html|dot&depth=2&direction=both
async fn get_graph_centered(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(params): Query<GraphQuery>,
) -> impl IntoResponse {
    let format = params.format.as_deref().unwrap_or("json");
    let depth = params.depth.unwrap_or(2);
    let direction = params.direction.as_deref().unwrap_or("both");
    let dir = state.dir.as_str();

    match format {
        "html" => match bd::graph_html(dir, Some(&id)).await {
            Ok(s) => Html(s).into_response(),
            Err(e) => internal_error(e).into_response(),
        },
        "dot" => match bd::graph_dot(dir, Some(&id)).await {
            Ok(s) => plain_text(s),
            Err(e) => internal_error(e).into_response(),
        },
        _ => match bd::build_centered_graph(dir, &id, depth, direction).await {
            Ok(graph) => (StatusCode::OK, Json(graph)).into_response(),
            Err(e) => internal_error(e).into_response(),
        },
    }
}

// ── Task CRUD handlers ────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct CreateTaskBody {
    pub title: String,
    #[serde(rename = "type")]
    pub issue_type: Option<String>,
    pub priority: Option<u8>,
    pub parent: Option<String>,
    pub description: Option<String>,
    pub labels: Option<Vec<String>>,
}

/// POST /api/tasks
async fn create_task(
    State(state): State<AppState>,
    Json(body): Json<CreateTaskBody>,
) -> impl IntoResponse {
    if body.title.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "title is required"})),
        ).into_response();
    }
    let labels = body.labels.unwrap_or_default();
    match bd::create_task(
        state.dir.as_str(),
        &body.title,
        body.issue_type.as_deref(),
        body.priority,
        body.parent.as_deref(),
        body.description.as_deref(),
        &labels,
    ).await {
        Ok(id) => (StatusCode::CREATED, Json(serde_json::json!({"id": id}))).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

#[derive(Deserialize)]
pub struct UpdateTaskBody {
    pub title: Option<String>,
    pub priority: Option<u8>,
    pub status: Option<String>,
    #[serde(rename = "type")]
    pub issue_type: Option<String>,
    pub assignee: Option<String>,
    pub description: Option<String>,
    pub notes: Option<String>,
}

/// PATCH /api/tasks/:id
async fn update_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateTaskBody>,
) -> impl IntoResponse {
    match bd::update_task(
        state.dir.as_str(),
        &id,
        body.title.as_deref(),
        body.priority,
        body.status.as_deref(),
        body.issue_type.as_deref(),
        body.assignee.as_deref(),
        body.description.as_deref(),
        body.notes.as_deref(),
    ).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

/// POST /api/tasks/:id/claim
async fn claim_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match bd::claim_task(state.dir.as_str(), &id).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct CloseTaskBody {
    pub reason: Option<String>,
}

/// POST /api/tasks/:id/close
async fn close_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
    body: Option<Json<CloseTaskBody>>,
) -> impl IntoResponse {
    let reason = body.and_then(|b| b.reason.clone());
    match bd::close_task(state.dir.as_str(), &id, reason.as_deref()).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

/// POST /api/tasks/:id/reopen
async fn reopen_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match bd::reopen_task(state.dir.as_str(), &id).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({"ok": true}))).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

// ── Stats & epics handlers ────────────────────────────────────────────────────

/// GET /api/stats
async fn get_stats(State(state): State<AppState>) -> impl IntoResponse {
    match bd::get_stats(state.dir.as_str()).await {
        Ok(s) => (StatusCode::OK, Json(s)).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

#[derive(Deserialize)]
pub struct CountsQuery {
    pub group_by: Option<String>,
}

/// GET /api/stats/counts?group_by=status|priority|type|assignee
async fn get_counts(
    State(state): State<AppState>,
    Query(params): Query<CountsQuery>,
) -> impl IntoResponse {
    let group_by = params.group_by.as_deref().unwrap_or("status");
    match bd::count_by(state.dir.as_str(), group_by).await {
        Ok(v) => (StatusCode::OK, Json(v)).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

/// GET /api/epics
async fn get_epics(State(state): State<AppState>) -> impl IntoResponse {
    match bd::epic_status(state.dir.as_str()).await {
        Ok(v) => (StatusCode::OK, Json(v)).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

// ── Critical path engine handlers (ramiel-7ml) ──────────────────────────────

/// GET /api/tasks/ranked — ready tasks sorted by impact score descending
async fn get_tasks_ranked(State(state): State<AppState>) -> impl IntoResponse {
    match bd::list_ready_ranked(state.dir.as_str()).await {
        Ok(v) => (StatusCode::OK, Json(v)).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

/// GET /api/bottlenecks — top bottleneck tasks with fan-out details
async fn get_bottlenecks(State(state): State<AppState>) -> impl IntoResponse {
    match bd::get_bottlenecks(state.dir.as_str()).await {
        Ok(v) => (StatusCode::OK, Json(v)).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

/// GET /api/critical-path — ordered critical path chain
async fn get_critical_path(State(state): State<AppState>) -> impl IntoResponse {
    match bd::get_critical_path(state.dir.as_str()).await {
        Ok(v) => (StatusCode::OK, Json(v)).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

// ── Stale issues & triage handlers (ramiel-pjd.3) ────────────────────────────

#[derive(Deserialize)]
pub struct StaleQuery {
    pub days: Option<u64>,
}

/// GET /api/tasks/stale?days=14 — stale tasks with severity classification (default 14 days)
async fn get_tasks_stale(
    State(state): State<AppState>,
    Query(params): Query<StaleQuery>,
) -> impl IntoResponse {
    let days = params.days.unwrap_or(14);
    match bd::list_stale_enriched(state.dir.as_str(), days).await {
        Ok(tasks) => (StatusCode::OK, Json(serde_json::to_value(tasks).unwrap())).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

/// GET /api/triage — actionable triage suggestions for stale tasks
async fn get_triage(State(state): State<AppState>) -> impl IntoResponse {
    match bd::get_triage_suggestions(state.dir.as_str()).await {
        Ok(suggestions) => {
            (StatusCode::OK, Json(serde_json::to_value(suggestions).unwrap())).into_response()
        }
        Err(e) => internal_error(e).into_response(),
    }
}

// ── Velocity analytics handlers (ramiel-26d) ─────────────────────────────────

/// GET /api/velocity — aggregate velocity metrics (throughput, trend, lead times)
async fn get_velocity(State(state): State<AppState>) -> impl IntoResponse {
    match bd::get_velocity_metrics(state.dir.as_str()).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::to_value(v).unwrap())).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

#[derive(Deserialize)]
pub struct VelocityHistoryQuery {
    pub weeks: Option<u32>,
}

/// GET /api/velocity/history?weeks=8 — weekly snapshots for charting
async fn get_velocity_history(
    State(state): State<AppState>,
    Query(params): Query<VelocityHistoryQuery>,
) -> impl IntoResponse {
    let weeks = params.weeks.unwrap_or(8);
    match bd::get_velocity_history(state.dir.as_str(), weeks).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::to_value(v).unwrap())).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}

/// GET /api/epics/burndown — per-epic burndown data
async fn get_epics_burndown(State(state): State<AppState>) -> impl IntoResponse {
    match bd::get_epics_burndown(state.dir.as_str()).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::to_value(v).unwrap())).into_response(),
        Err(e) => internal_error(e).into_response(),
    }
}
