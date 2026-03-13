use anyhow::{Context, Result};
use serde::Deserialize;
use tokio::process::Command;

/// Minimal task record matching bd list/search/query JSON output
#[allow(dead_code)]
#[derive(Deserialize, Debug, Clone, serde::Serialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub status: String,
    pub priority: Option<i64>,
    pub issue_type: Option<String>,
    pub owner: Option<String>,
    pub parent: Option<String>,
    pub labels: Option<Vec<String>>,
}

/// Enriched task from bd show --json (returned as 1-element array)
#[allow(dead_code)]
#[derive(Deserialize, Debug, Clone, serde::Serialize)]
pub struct TaskDetail {
    pub id: String,
    pub title: String,
    pub status: String,
    pub priority: Option<i64>,
    pub issue_type: Option<String>,
    pub owner: Option<String>,
    pub parent: Option<String>,
    pub labels: Option<Vec<String>>,
    pub description: Option<String>,
    pub design: Option<String>,
    pub notes: Option<String>,
    pub acceptance_criteria: Option<String>,
    pub dependencies: Option<Vec<DepTask>>,
}

#[allow(dead_code)]
#[derive(Deserialize, Debug, Clone, serde::Serialize)]
pub struct DepTask {
    pub id: String,
    pub title: Option<String>,
    pub status: Option<String>,
    pub priority: Option<i64>,
    pub dependency_type: String,
}

#[allow(dead_code)]
#[derive(Deserialize, Debug, Clone, serde::Serialize)]
pub struct Comment {
    pub author: Option<String>,
    pub body: String,
    pub created_at: Option<String>,
}

async fn run_bd(dir: &str, args: &[&str]) -> Result<String> {
    let output = Command::new("bd")
        .args(args)
        .current_dir(dir)
        .output()
        .await
        .context("failed to run bd")?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        anyhow::bail!("bd exited with error: {}", stderr.trim())
    }
}

fn parse_tasks(raw: &str) -> Result<Vec<Task>> {
    serde_json::from_str(raw).context("failed to parse bd output as JSON array of tasks")
}

pub async fn list_tasks(dir: &str, status: Option<&str>, label: Option<&str>) -> Result<Vec<Task>> {
    match status {
        Some("ready") => {
            let raw = run_bd(dir, &["ready", "--json"]).await?;
            parse_tasks(&raw)
        }
        Some("in_progress") => {
            let raw = run_bd(dir, &["list", "--status", "in_progress", "--limit", "0", "--json"]).await?;
            parse_tasks(&raw)
        }
        Some("blocked") => {
            let raw = run_bd(dir, &["blocked", "--json"]).await?;
            parse_tasks(&raw)
        }
        _ => {
            // all
            let raw = run_bd(dir, &["list", "--limit", "0", "--json"]).await?;
            let mut tasks = parse_tasks(&raw)?;
            if let Some(lbl) = label {
                tasks.retain(|t| {
                    t.labels
                        .as_ref()
                        .map(|ls| ls.iter().any(|l| l == lbl))
                        .unwrap_or(false)
                });
            }
            Ok(tasks)
        }
    }
}

pub async fn list_ready(dir: &str) -> Result<Vec<Task>> {
    let raw = run_bd(dir, &["ready", "--json"]).await?;
    parse_tasks(&raw)
}

pub async fn list_blocked(dir: &str) -> Result<Vec<Task>> {
    let raw = run_bd(dir, &["blocked", "--json"]).await?;
    parse_tasks(&raw)
}

pub async fn get_detail(dir: &str, id: &str) -> Result<TaskDetail> {
    let raw = run_bd(dir, &["show", id, "--json"])
        .await
        .with_context(|| format!("bd show {} failed", id))?;

    let items: Vec<TaskDetail> =
        serde_json::from_str(&raw).context("failed to parse bd show output")?;

    items
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("bd show returned empty array for {}", id))
}

pub async fn search_tasks(dir: &str, q: &str) -> Result<Vec<Task>> {
    let raw = run_bd(dir, &["search", q, "--json"]).await?;
    parse_tasks(&raw)
}

pub async fn query_tasks(dir: &str, q: &str) -> Result<Vec<Task>> {
    let raw = run_bd(dir, &["query", q, "--json"]).await?;
    parse_tasks(&raw)
}

pub async fn list_labels(dir: &str) -> Result<Vec<String>> {
    let raw = run_bd(dir, &["label", "list-all", "--json"]).await?;
    serde_json::from_str(&raw).context("failed to parse label list-all output")
}

pub async fn add_label(dir: &str, id: &str, label: &str) -> Result<()> {
    run_bd(dir, &["label", "add", label, id]).await.map(|_| ())
}

pub async fn remove_label(dir: &str, id: &str, label: &str) -> Result<()> {
    run_bd(dir, &["label", "remove", label, id])
        .await
        .map(|_| ())
}

pub async fn get_comments(dir: &str, id: &str) -> Result<Vec<Comment>> {
    let raw = run_bd(dir, &["comments", id, "--json"])
        .await
        .with_context(|| format!("bd comments {} failed", id))?;
    serde_json::from_str(&raw).context("failed to parse bd comments output")
}

pub async fn add_comment(dir: &str, id: &str, body: &str) -> Result<()> {
    run_bd(dir, &["comments", "add", id, "--body", body])
        .await
        .map(|_| ())
}
