use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::ServeDir;

use crate::bd;

#[derive(Clone)]
pub struct AppState {
    pub dir: Arc<String>,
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
    let state = AppState {
        dir: Arc::new(dir),
    };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let api = Router::new()
        .route("/tasks", get(get_tasks))
        .route("/tasks/ready", get(get_tasks_ready))
        .route("/tasks/blocked", get(get_tasks_blocked))
        .route("/tasks/:id", get(get_task))
        .route("/tasks/:id/labels", post(post_label))
        .route("/tasks/:id/labels/:label", delete(delete_label))
        .route("/tasks/:id/comments", get(get_comments).post(post_comment))
        .route("/search", get(search))
        .route("/query", get(query))
        .route("/labels", get(get_labels));

    let app = Router::new()
        .nest("/api", api)
        .nest_service("/", ServeDir::new("static").append_index_html_on_directories(true))
        .layer(cors)
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", port)).await?;
    axum::serve(listener, app).await?;
    Ok(())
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
