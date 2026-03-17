use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::process::Command;

use crate::models::{
    CloseResult, Comment, CreateParams, DbStats, Direction, EpicStatus, HistoryEntry, ListFilters,
    StaleSeverity, StaleTask, Task, TaskDetail, TriageSuggestion, UpdateParams,
};

// ── BeadsClient ───────────────────────────────────────────────────────────────

/// Async client for the `bd` CLI. All commands run in the configured working directory.
pub struct BeadsClient {
    cwd: PathBuf,
}

#[allow(dead_code)]
impl BeadsClient {
    pub fn new(cwd: impl Into<PathBuf>) -> Self {
        Self { cwd: cwd.into() }
    }

    pub fn current_dir() -> Result<Self> {
        Ok(Self::new(std::env::current_dir()?))
    }

    // ── Core helpers ──────────────────────────────────────────────────────────

    /// Run a `bd` command, return stdout on success or bail with stderr.
    pub async fn run_bd(&self, args: &[&str]) -> Result<String> {
        let output = Command::new("bd")
            .args(args)
            .current_dir(&self.cwd)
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

    async fn run_git(&self, args: &[&str]) -> Result<String> {
        let output = Command::new("git")
            .args(args)
            .current_dir(&self.cwd)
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

    fn parse_tasks(raw: &str) -> Result<Vec<Task>> {
        serde_json::from_str(raw).context("failed to parse bd output as JSON array of tasks")
    }

    // ── Version ───────────────────────────────────────────────────────────────

    pub async fn version(&self) -> Result<String> {
        let output = Command::new("bd")
            .arg("--version")
            .current_dir(&self.cwd)
            .output()
            .await
            .context("failed to run bd --version")?;
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    // ── List variants ─────────────────────────────────────────────────────────

    pub async fn list_all(&self) -> Result<Vec<Task>> {
        Self::parse_tasks(
            &self
                .run_bd(&["list", "--limit", "0", "--json"])
                .await
                .context("bd list failed")?,
        )
    }

    pub async fn list_ready(&self) -> Result<Vec<Task>> {
        Self::parse_tasks(
            &self.run_bd(&["ready", "--json"]).await.context("bd ready failed")?,
        )
    }

    pub async fn list_blocked(&self) -> Result<Vec<Task>> {
        Self::parse_tasks(
            &self
                .run_bd(&["blocked", "--json"])
                .await
                .context("bd blocked failed")?,
        )
    }

    pub async fn list_in_progress(&self) -> Result<Vec<Task>> {
        Self::parse_tasks(
            &self
                .run_bd(&["list", "--status", "in_progress", "--limit", "0", "--json"])
                .await
                .context("bd list --status in_progress failed")?,
        )
    }

    /// List tasks with fine-grained filters.
    pub async fn list_filtered(&self, filters: &ListFilters) -> Result<Vec<Task>> {
        let mut args: Vec<String> = vec!["list".into(), "--json".into()];

        if let Some(ref s) = filters.status {
            if s != "all" {
                args.push("--status".into());
                args.push(s.clone());
            }
        }
        let limit = filters.limit.unwrap_or(0).to_string();
        args.push("--limit".into());
        args.push(limit);

        if let Some(ref p) = filters.priority {
            args.push("--priority".into());
            args.push(p.clone());
        }
        if let Some(ref t) = filters.issue_type {
            args.push("--type".into());
            args.push(t.clone());
        }
        if let Some(ref a) = filters.assignee {
            args.push("--assignee".into());
            args.push(a.clone());
        }
        if let Some(ref l) = filters.label {
            args.push("--label".into());
            args.push(l.clone());
        }
        if let Some(ref s) = filters.sort {
            args.push("--sort".into());
            args.push(s.clone());
        }
        if filters.reverse {
            args.push("--reverse".into());
        }
        if let Some(ref parent) = filters.parent {
            args.push("--parent".into());
            args.push(parent.clone());
        }

        let args_ref: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        Self::parse_tasks(&self.run_bd(&args_ref).await.context("bd list failed")?)
    }

    // ── Detail ────────────────────────────────────────────────────────────────

    pub async fn get_detail(&self, id: &str) -> Result<TaskDetail> {
        let raw = self
            .run_bd(&["show", id, "--json"])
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

    // ── Search & Query ────────────────────────────────────────────────────────

    /// Full-text search with optional status and limit filters.
    pub async fn search(&self, query: &str, filters: &ListFilters) -> Result<Vec<Task>> {
        let mut args: Vec<String> = vec!["search".into(), query.into(), "--json".into()];
        if let Some(ref s) = filters.status {
            args.push("--status".into());
            args.push(s.clone());
        }
        if let Some(limit) = filters.limit {
            args.push("--limit".into());
            args.push(limit.to_string());
        }
        let args_ref: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        Self::parse_tasks(&self.run_bd(&args_ref).await.context("bd search failed")?)
    }

    /// Expression-based query.
    pub async fn query(&self, expression: &str) -> Result<Vec<Task>> {
        Self::parse_tasks(
            &self
                .run_bd(&["query", expression, "--json"])
                .await
                .context("bd query failed")?,
        )
    }

    // ── Stats & Counts ────────────────────────────────────────────────────────

    /// Overall database statistics from `bd status --json`.
    pub async fn stats(&self) -> Result<DbStats> {
        let raw = self
            .run_bd(&["status", "--json"])
            .await
            .context("bd status failed")?;
        serde_json::from_str(&raw).context("failed to parse bd status output")
    }

    /// Task counts grouped by status from `bd count --group-by status --json`.
    pub async fn count_by_status(&self) -> Result<HashMap<String, u64>> {
        let raw = self
            .run_bd(&["count", "--group-by", "status", "--json"])
            .await
            .context("bd count --group-by status failed")?;
        serde_json::from_str(&raw).context("failed to parse bd count output")
    }

    /// Task counts grouped by priority from `bd count --group-by priority --json`.
    pub async fn count_by_priority(&self) -> Result<HashMap<String, u64>> {
        let raw = self
            .run_bd(&["count", "--group-by", "priority", "--json"])
            .await
            .context("bd count --group-by priority failed")?;
        serde_json::from_str(&raw).context("failed to parse bd count output")
    }

    /// Task counts grouped by type from `bd count --group-by type --json`.
    pub async fn count_by_type(&self) -> Result<HashMap<String, u64>> {
        let raw = self
            .run_bd(&["count", "--group-by", "type", "--json"])
            .await
            .context("bd count --group-by type failed")?;
        serde_json::from_str(&raw).context("failed to parse bd count output")
    }

    /// Epic progress summary from `bd epic status --json`.
    pub async fn epic_status(&self) -> Result<Vec<EpicStatus>> {
        let raw = self
            .run_bd(&["epic", "status", "--json"])
            .await
            .context("bd epic status failed")?;
        serde_json::from_str(&raw).context("failed to parse bd epic status output")
    }

    // ── Write Operations ──────────────────────────────────────────────────────

    /// Create a new task and return its ID.
    pub async fn create_task(&self, params: &CreateParams) -> Result<String> {
        let priority_str;
        let labels_str;
        let mut args: Vec<&str> = vec!["create", &params.title, "--json"];

        if let Some(ref t) = params.issue_type {
            args.push("--type");
            args.push(t.as_str());
        }
        if let Some(p) = params.priority {
            priority_str = p.to_string();
            args.push("--priority");
            args.push(&priority_str);
        }
        if let Some(ref parent) = params.parent {
            args.push("--parent");
            args.push(parent.as_str());
        }
        if let Some(ref labels) = params.labels {
            labels_str = labels.join(",");
            args.push("--labels");
            args.push(&labels_str);
        }
        if let Some(ref d) = params.description {
            args.push("--description");
            args.push(d.as_str());
        }
        if let Some(ref a) = params.assignee {
            args.push("--assignee");
            args.push(a.as_str());
        }

        let raw = self.run_bd(&args).await.context("bd create failed")?;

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

    /// Update fields of an existing task.
    pub async fn update_task(&self, id: &str, changes: &UpdateParams) -> Result<()> {
        let priority_str;
        let labels_str;
        let mut args: Vec<&str> = vec!["update", id];

        if let Some(ref t) = changes.title {
            args.push("--title");
            args.push(t.as_str());
        }
        if let Some(p) = changes.priority {
            priority_str = p.to_string();
            args.push("--priority");
            args.push(&priority_str);
        }
        if let Some(ref s) = changes.status {
            args.push("--status");
            args.push(s.as_str());
        }
        if let Some(ref t) = changes.issue_type {
            args.push("--type");
            args.push(t.as_str());
        }
        if let Some(ref parent) = changes.parent {
            args.push("--parent");
            args.push(parent.as_str());
        }
        if let Some(ref labels) = changes.labels {
            labels_str = labels.join(",");
            args.push("--labels");
            args.push(&labels_str);
        }
        if let Some(ref d) = changes.description {
            args.push("--description");
            args.push(d.as_str());
        }
        if let Some(ref a) = changes.assignee {
            args.push("--assignee");
            args.push(a.as_str());
        }
        if let Some(ref n) = changes.notes {
            args.push("--notes");
            args.push(n.as_str());
        }

        self.run_bd(&args).await.map(|_| ())
    }

    pub async fn claim_task(&self, id: &str) -> Result<()> {
        self.run_bd(&["update", id, "--claim"]).await.map(|_| ())
    }

    /// Close a task and return its ID plus any newly suggested tasks.
    pub async fn close_task(&self, id: &str, reason: Option<&str>) -> Result<CloseResult> {
        let mut args: Vec<&str> = vec!["close", id, "--suggest-next", "--json"];
        let reason_owned;
        if let Some(r) = reason {
            reason_owned = r.to_string();
            args.push("--reason");
            args.push(&reason_owned);
        }

        let output = Command::new("bd")
            .args(&args)
            .current_dir(&self.cwd)
            .output()
            .await
            .context("failed to run bd close")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("bd close failed: {}", stderr.trim());
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        // bd close --suggest-next --json returns an array of suggested tasks
        let suggested_next: Vec<Task> = serde_json::from_str::<Vec<serde_json::Value>>(&stdout)
            .ok()
            .map(|arr| {
                arr.into_iter()
                    .filter_map(|v| serde_json::from_value(v).ok())
                    .collect()
            })
            .unwrap_or_default();

        Ok(CloseResult {
            closed_id: id.to_string(),
            suggested_next,
        })
    }

    pub async fn reopen_task(&self, id: &str) -> Result<()> {
        self.run_bd(&["reopen", id]).await.map(|_| ())
    }

    // ── Comments ──────────────────────────────────────────────────────────────

    pub async fn get_comments(&self, id: &str) -> Result<Vec<Comment>> {
        let raw = self
            .run_bd(&["comments", id, "--json"])
            .await
            .with_context(|| format!("bd comments {} failed", id))?;
        serde_json::from_str(&raw).context("failed to parse bd comments output as JSON")
    }

    pub async fn add_comment(&self, id: &str, body: &str) -> Result<()> {
        self.run_bd(&["comments", "add", id, "--body", body])
            .await
            .with_context(|| format!("bd comments add {} failed", id))?;
        Ok(())
    }

    // ── Dependencies ──────────────────────────────────────────────────────────

    /// Get the dependency tree for a task (returns raw JSON for flexibility).
    pub async fn dep_tree(
        &self,
        id: &str,
        direction: Direction,
        max_depth: Option<u32>,
    ) -> Result<serde_json::Value> {
        let depth_str;
        let mut args = vec!["dep", "tree", id, "--direction", direction.as_str(), "--json"];
        if let Some(d) = max_depth {
            depth_str = d.to_string();
            args.push("--max-depth");
            args.push(&depth_str);
        }
        let raw = self
            .run_bd(&args)
            .await
            .with_context(|| format!("bd dep tree {} failed", id))?;
        serde_json::from_str(&raw).context("failed to parse bd dep tree output")
    }

    /// Add a dependency between two tasks. `dep_type` is e.g. "blocks", "parent-child".
    pub async fn dep_add(&self, id: &str, target: &str, dep_type: &str) -> Result<()> {
        self.run_bd(&["dep", "add", id, target, "--type", dep_type])
            .await
            .with_context(|| format!("bd dep add {} {} failed", id, target))?;
        Ok(())
    }

    /// Remove a dependency from a task.
    pub async fn dep_remove(&self, id: &str, target: &str) -> Result<()> {
        self.run_bd(&["dep", "remove", id, target])
            .await
            .with_context(|| format!("bd dep remove {} {} failed", id, target))?;
        Ok(())
    }

    /// Detect dependency cycles.
    pub async fn dep_cycles(&self) -> Result<Vec<Vec<String>>> {
        let raw = self
            .run_bd(&["dep", "cycles", "--json"])
            .await
            .context("bd dep cycles failed")?;
        serde_json::from_str(&raw).context("failed to parse bd dep cycles output")
    }

    // ── Graph ─────────────────────────────────────────────────────────────────

    /// Get the HTML graph for an optional task id.
    pub async fn graph_html(&self, id: Option<&str>) -> Result<String> {
        match id {
            Some(id) => self.run_bd(&["graph", id, "--html"]).await,
            None => self.run_bd(&["graph", "--html"]).await,
        }
        .context("bd graph --html failed")
    }

    /// Get the DOT graph for an optional task id.
    pub async fn graph_dot(&self, id: Option<&str>) -> Result<String> {
        match id {
            Some(id) => self.run_bd(&["graph", id, "--dot"]).await,
            None => self.run_bd(&["graph", "--dot"]).await,
        }
        .context("bd graph --dot failed")
    }

    // ── Labels ────────────────────────────────────────────────────────────────

    pub async fn list_all_labels(&self) -> Result<Vec<String>> {
        let raw = self
            .run_bd(&["label", "list-all", "--json"])
            .await
            .context("bd label list-all failed")?;
        serde_json::from_str(&raw).context("failed to parse bd label list-all output")
    }

    pub async fn add_label(&self, id: &str, label: &str) -> Result<()> {
        self.run_bd(&["label", "add", label, id])
            .await
            .with_context(|| format!("bd label add {} {} failed", label, id))?;
        Ok(())
    }

    pub async fn remove_label(&self, id: &str, label: &str) -> Result<()> {
        self.run_bd(&["label", "remove", label, id])
            .await
            .with_context(|| format!("bd label remove {} {} failed", label, id))?;
        Ok(())
    }

    // ── Analysis ─────────────────────────────────────────────────────────────

    /// Compute bottleneck ranking for all tasks.
    ///
    /// Fetches all task details, builds the dependency graph, and runs
    /// bottleneck detection. Returns tasks ranked by impact score descending.
    pub async fn bottlenecks(&self) -> Result<Vec<crate::impact::BottleneckEntry>> {
        let all_tasks = self.list_all().await?;
        let mut details = Vec::with_capacity(all_tasks.len());
        for task in &all_tasks {
            match self.get_detail(&task.id).await {
                Ok(detail) => details.push(detail),
                Err(_) => continue,
            }
        }
        let (tasks, blocks_graph) = crate::impact::build_graph(&details);
        Ok(crate::impact::detect_bottlenecks(&tasks, &blocks_graph))
    }

    // ── Stale Issue Detection ────────────────────────────────────────────────

    /// List stale tasks — issues not updated within `threshold_days`.
    /// Classifies each by severity: warning (>7d), stale (>14d), abandoned (>30d).
    pub async fn list_stale(&self, threshold_days: u32) -> Result<Vec<StaleTask>> {
        let days_str = threshold_days.to_string();
        let raw = self
            .run_bd(&["stale", "--days", &days_str, "--limit", "0", "--json"])
            .await
            .context("bd stale failed")?;

        // bd stale --json returns tasks in the standard format; enrich with staleness
        let tasks: Vec<Task> = serde_json::from_str(&raw)
            .context("failed to parse bd stale output")?;

        let now = chrono::Utc::now();
        let stale_tasks: Vec<StaleTask> = tasks
            .into_iter()
            .filter_map(|t| {
                let days = t.updated_at.as_deref()
                    .and_then(|u| chrono::DateTime::parse_from_rfc3339(u).ok())
                    .map(|updated| {
                        let diff = now.signed_duration_since(updated);
                        diff.num_days().max(0) as u64
                    })
                    .unwrap_or(threshold_days as u64);

                let severity = StaleSeverity::from_days(days)?;

                Some(StaleTask {
                    id: t.id,
                    title: t.title,
                    status: t.status,
                    priority: t.priority,
                    issue_type: t.issue_type,
                    owner: t.owner,
                    updated_at: t.updated_at,
                    staleness_days: days,
                    severity: severity.label().to_string(),
                })
            })
            .collect();

        Ok(stale_tasks)
    }

    /// Generate triage suggestions for stale issues:
    /// - "close" if blocked with no blockers active, or low priority + abandoned
    /// - "defer" if low priority and untouched
    /// - "reassign" if in_progress but owner may be inactive
    pub async fn get_triage_suggestions(&self) -> Result<Vec<TriageSuggestion>> {
        let stale_tasks = self.list_stale(7).await?;
        let mut suggestions = Vec::new();

        for task in &stale_tasks {
            let (action, reason) = if task.status == "blocked" && task.staleness_days >= 30 {
                ("close", "Blocked and abandoned for 30+ days — likely no path forward")
            } else if task.status == "in_progress" && task.staleness_days >= 14 {
                ("reassign", "In-progress but no activity for 14+ days — owner may be inactive")
            } else if task.priority.unwrap_or(2) >= 3 && task.staleness_days >= 14 {
                ("defer", "Low priority and untouched for 14+ days")
            } else if task.staleness_days >= 30 {
                ("close", "Untouched for 30+ days — may no longer be relevant")
            } else {
                continue;
            };

            suggestions.push(TriageSuggestion {
                task_id: task.id.clone(),
                title: task.title.clone(),
                staleness_days: task.staleness_days,
                severity: task.severity.clone(),
                action: action.to_string(),
                reason: reason.to_string(),
            });
        }

        Ok(suggestions)
    }

    // ── User ──────────────────────────────────────────────────────────────────

    /// Return the current user identity (bd config → git config fallback).
    pub async fn current_user(&self) -> Result<String> {
        if let Ok(email) = self.run_bd(&["config", "get", "user.email"]).await {
            let email = email.trim().to_string();
            if !email.is_empty() {
                return Ok(email);
            }
        }
        self.run_git(&["config", "user.email"]).await
    }
}

// ── Free-function shims for TUI backward compatibility ────────────────────────
// These create a BeadsClient pointed at the current working directory and delegate.

pub async fn claim_task(id: &str) -> Result<()> {
    BeadsClient::current_dir()?.claim_task(id).await
}

/// Backward-compat shim: returns IDs of suggested-next tasks.
pub async fn close_task(id: &str, reason: Option<&str>) -> Result<Vec<String>> {
    let result = BeadsClient::current_dir()?.close_task(id, reason).await?;
    Ok(result.suggested_next.into_iter().map(|t| t.id).collect())
}

pub async fn reopen_task(id: &str) -> Result<()> {
    BeadsClient::current_dir()?.reopen_task(id).await
}

pub async fn get_current_user() -> Result<String> {
    BeadsClient::current_dir()?.current_user().await
}

pub async fn list_ready() -> Result<Vec<Task>> {
    BeadsClient::current_dir()?.list_ready().await
}

pub async fn list_in_progress() -> Result<Vec<Task>> {
    BeadsClient::current_dir()?.list_in_progress().await
}

pub async fn list_blocked() -> Result<Vec<Task>> {
    BeadsClient::current_dir()?.list_blocked().await
}

pub async fn list_all() -> Result<Vec<Task>> {
    BeadsClient::current_dir()?.list_all().await
}

pub async fn get_comments(id: &str) -> Result<Vec<Comment>> {
    BeadsClient::current_dir()?.get_comments(id).await
}

pub async fn add_comment(id: &str, body: &str) -> Result<()> {
    BeadsClient::current_dir()?.add_comment(id, body).await
}

pub async fn get_history(id: &str) -> Result<Vec<HistoryEntry>> {
    let raw = BeadsClient::current_dir()?
        .run_bd(&["history", id, "--json"])
        .await
        .with_context(|| format!("bd history {} failed", id))?;
    serde_json::from_str(&raw).context("failed to parse bd history output as JSON")
}

pub async fn get_detail(id: &str) -> Result<TaskDetail> {
    BeadsClient::current_dir()?.get_detail(id).await
}


pub async fn list_all_labels() -> Result<Vec<String>> {
    BeadsClient::current_dir()?.list_all_labels().await
}

pub async fn add_label(id: &str, label: &str) -> Result<()> {
    BeadsClient::current_dir()?.add_label(id, label).await
}

pub async fn remove_label(id: &str, label: &str) -> Result<()> {
    BeadsClient::current_dir()?.remove_label(id, label).await
}

pub async fn update_task(id: &str, params: &crate::models::UpdateParams) -> Result<()> {
    BeadsClient::current_dir()?.update_task(id, params).await
}

/// Backward-compat shim with positional params (used by TUI create modal).
pub async fn create_task(
    title: &str,
    issue_type: &str,
    priority: u8,
    parent: Option<&str>,
    labels: Option<&str>,
    description: Option<&str>,
) -> Result<String> {
    let params = CreateParams {
        title: title.to_string(),
        issue_type: Some(issue_type.to_string()),
        priority: Some(priority),
        parent: parent.map(|s| s.to_string()),
        labels: labels.map(|l| l.split(',').map(|s| s.trim().to_string()).collect()),
        description: description.map(|s| s.to_string()),
        assignee: None,
    };
    BeadsClient::current_dir()?.create_task(&params).await
}

pub async fn bottlenecks() -> Result<Vec<crate::impact::BottleneckEntry>> {
    BeadsClient::current_dir()?.bottlenecks().await
}

pub async fn list_stale(threshold_days: u32) -> Result<Vec<StaleTask>> {
    BeadsClient::current_dir()?.list_stale(threshold_days).await
}

pub async fn get_triage_suggestions() -> Result<Vec<TriageSuggestion>> {
    BeadsClient::current_dir()?.get_triage_suggestions().await
}
