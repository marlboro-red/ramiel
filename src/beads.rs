use anyhow::{Context, Result};
use tokio::process::Command;

use crate::models::{Comment, Task, TaskDetail};

async fn run_bd(args: &[&str]) -> Result<String> {
    let output = Command::new("bd")
        .args(args)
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
    serde_json::from_str(raw).context("failed to parse bd output as JSON")
}

pub async fn list_ready() -> Result<Vec<Task>> {
    parse_tasks(&run_bd(&["ready", "--json"]).await.context("bd ready failed")?)
}

pub async fn list_in_progress() -> Result<Vec<Task>> {
    parse_tasks(
        &run_bd(&["list", "--status", "in_progress", "--limit", "0", "--json"])
            .await
            .context("bd list --status in_progress failed")?,
    )
}

pub async fn list_blocked() -> Result<Vec<Task>> {
    parse_tasks(
        &run_bd(&["blocked", "--json"])
            .await
            .context("bd blocked failed")?,
    )
}

pub async fn list_all() -> Result<Vec<Task>> {
    parse_tasks(
        &run_bd(&["list", "--limit", "0", "--json"])
            .await
            .context("bd list failed")?,
    )
}

pub async fn get_comments(id: &str) -> Result<Vec<Comment>> {
    let raw = run_bd(&["comments", id, "--json"])
        .await
        .with_context(|| format!("bd comments {} failed", id))?;
    serde_json::from_str(&raw).context("failed to parse bd comments output as JSON")
}

pub async fn add_comment(id: &str, body: &str) -> Result<()> {
    run_bd(&["comments", "add", id, "--body", body])
        .await
        .with_context(|| format!("bd comments add {} failed", id))?;
    Ok(())
}

pub async fn get_detail(id: &str) -> Result<TaskDetail> {
    let raw = run_bd(&["show", id, "--json"])
        .await
        .with_context(|| format!("bd show {} failed", id))?;

    // bd show returns a JSON array; take the first element
    let items: Vec<TaskDetail> =
        serde_json::from_str(&raw).context("failed to parse bd show output as JSON")?;

    items
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("bd show returned empty array for {}", id))
}
