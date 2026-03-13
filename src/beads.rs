use anyhow::{Context, Result};
use tokio::process::Command;

use crate::models::{Comment, HistoryEntry, Task, TaskDetail};

pub async fn claim_task(id: &str) -> Result<()> {
    run_bd(&["update", id, "--claim"]).await.map(|_| ())
}

pub async fn close_task(id: &str, reason: Option<&str>) -> Result<Vec<String>> {
    let mut cmd = Command::new("bd");
    cmd.arg("close").arg(id).arg("--suggest-next").arg("--json");
    if let Some(r) = reason {
        cmd.arg("--reason").arg(r);
    }

    let output = cmd.output().await.context("failed to run bd close")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("bd close failed: {}", stderr.trim());
    }

    // Parse stdout for newly unblocked task IDs
    let stdout = String::from_utf8_lossy(&output.stdout);
    let unblocked = serde_json::from_str::<Vec<serde_json::Value>>(&stdout)
        .ok()
        .map(|tasks| {
            tasks
                .iter()
                .filter_map(|t| t.get("id")?.as_str().map(|s| s.to_string()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    Ok(unblocked)
}

pub async fn reopen_task(id: &str) -> Result<()> {
    run_bd(&["reopen", id]).await.map(|_| ())
}

async fn run_git(args: &[&str]) -> Result<String> {
    let output = tokio::process::Command::new("git")
        .args(args)
        .output()
        .await
        .context("failed to run git")?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        anyhow::bail!("git exited with error: {}", stderr.trim())
    }
}

pub async fn get_current_user() -> Result<String> {
    if let Ok(email) = run_bd(&["config", "get", "user.email"]).await {
        let email = email.trim().to_string();
        if !email.is_empty() {
            return Ok(email);
        }
    }
    run_git(&["config", "user.email"]).await
}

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
    run_bd(&["comments", "add", id, body])
        .await
        .with_context(|| format!("bd comments add {} failed", id))?;
    Ok(())
}

pub async fn get_history(id: &str) -> Result<Vec<HistoryEntry>> {
    let raw = run_bd(&["history", id, "--json"])
        .await
        .with_context(|| format!("bd history {} failed", id))?;
    serde_json::from_str(&raw).context("failed to parse bd history output as JSON")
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

pub async fn list_all_labels() -> Result<Vec<String>> {
    let raw = run_bd(&["label", "list-all", "--json"])
        .await
        .context("bd label list-all failed")?;
    serde_json::from_str(&raw).context("failed to parse bd label list-all output as JSON")
}

pub async fn add_label(id: &str, label: &str) -> Result<()> {
    run_bd(&["label", "add", id, label])
        .await
        .with_context(|| format!("bd label add {} {} failed", id, label))?;
    Ok(())
}

pub async fn remove_label(id: &str, label: &str) -> Result<()> {
    run_bd(&["label", "remove", id, label])
        .await
        .with_context(|| format!("bd label remove {} {} failed", id, label))?;
    Ok(())
}

pub async fn create_task(
    title: &str,
    issue_type: &str,
    priority: u8,
    parent: Option<&str>,
    labels: Option<&str>,
    description: Option<&str>,
) -> Result<String> {
    let priority_str = priority.to_string();
    let mut args: Vec<&str> = vec![
        "create",
        title,
        "--type",
        issue_type,
        "--priority",
        &priority_str,
        "--json",
    ];
    if let Some(p) = parent {
        args.push("--parent");
        args.push(p);
    }
    if let Some(l) = labels {
        args.push("--labels");
        args.push(l);
    }
    if let Some(d) = description {
        args.push("--description");
        args.push(d);
    }

    let raw = run_bd(&args).await.context("bd create failed")?;

    // bd create --json returns either a JSON object or array — extract id from either
    let value: serde_json::Value =
        serde_json::from_str(&raw).context("failed to parse bd create output")?;

    let id = match &value {
        serde_json::Value::Array(arr) => arr
            .first()
            .and_then(|v| v.get("id"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        serde_json::Value::Object(_) => value
            .get("id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        _ => None,
    };

    id.ok_or_else(|| anyhow::anyhow!("bd create did not return an id"))
}
