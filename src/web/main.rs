use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;

use bdview::beads;
use bdview::models::Comment;

// ── State ────────────────────────────────────────────────────────────────────

#[derive(Clone)]
struct AppState;

// ── Response/Request types ────────────────────────────────────────────────────

#[derive(Serialize)]
struct CommentsResponse {
    comments: Vec<CommentDto>,
    count: usize,
}

#[derive(Serialize)]
struct CommentDto {
    author: String,
    body: String,
    created_at: String,
}

impl From<Comment> for CommentDto {
    fn from(c: Comment) -> Self {
        CommentDto {
            author: c.author.unwrap_or_else(|| "unknown".into()),
            body: c.body,
            created_at: c.created_at.unwrap_or_default(),
        }
    }
}

#[derive(Deserialize)]
struct AddCommentRequest {
    body: String,
}

#[derive(Serialize)]
struct SuccessResponse {
    success: bool,
}

#[derive(Serialize)]
struct ErrorResponse {
    error: String,
}

// ── Handlers ─────────────────────────────────────────────────────────────────

async fn get_comments_handler(
    State(AppState): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<CommentsResponse>, (StatusCode, Json<ErrorResponse>)> {
    let comments = beads::get_comments(&id).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        )
    })?;

    let dtos: Vec<CommentDto> = comments.into_iter().map(CommentDto::from).collect();
    let count = dtos.len();
    Ok(Json(CommentsResponse {
        comments: dtos,
        count,
    }))
}

async fn add_comment_handler(
    State(AppState): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<AddCommentRequest>,
) -> Result<(StatusCode, Json<SuccessResponse>), (StatusCode, Json<ErrorResponse>)> {
    if req.body.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "Comment body cannot be empty".into(),
            }),
        ));
    }

    beads::add_comment(&id, &req.body).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        )
    })?;

    Ok((StatusCode::CREATED, Json(SuccessResponse { success: true })))
}

// ── Router ───────────────────────────────────────────────────────────────────

fn api_router() -> Router {
    Router::new()
        .route(
            "/api/tasks/:id/comments",
            get(get_comments_handler).post(add_comment_handler),
        )
        .layer(CorsLayer::permissive())
        .with_state(AppState)
}

// ── Main ──────────────────────────────────────────────────────────────────────

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();

    // Parse --dir flag
    let repo_dir = args
        .windows(2)
        .find(|w| w[0] == "--dir")
        .map(|w| std::path::PathBuf::from(&w[1]))
        .unwrap_or_else(|| std::env::current_dir().expect("cannot determine cwd"));

    // Change to the repo dir so bd can find the .beads database
    std::env::set_current_dir(&repo_dir)?;

    let static_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("static");

    let app = api_router().fallback_service(ServeDir::new(&static_dir));

    let port = 3000u16;
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    println!("bdview-web listening on http://0.0.0.0:{port}");
    println!("Repo dir: {}", repo_dir.display());

    axum::serve(listener, app).await?;
    Ok(())
}
