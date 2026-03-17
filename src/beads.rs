use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::process::Command;

use crate::critical_path::{self, Bottleneck, DepGraph, TaskNode};
use crate::models::{
    CloseResult, Comment, CreateParams, DailySnapshot, DbStats, Direction, EpicStatus,
    HistoryEntry, LeadTimeSample, ListFilters, RankedTask, StaleSeverity, StaleTask, Task,
    TaskDetail, TriageAction, TriageSuggestion, UpdateParams, VelocityData, VelocityMetrics,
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

    // ── History ──────────────────────────────────────────────────────────

    /// Fetch version history for a single issue.
    pub async fn get_history(&self, id: &str) -> Result<Vec<HistoryEntry>> {
        let raw = self
            .run_bd(&["history", id, "--json"])
            .await
            .with_context(|| format!("bd history {} failed", id))?;
        serde_json::from_str(&raw).context("failed to parse bd history output as JSON")
    }

    // ── Velocity data harvesting ─────────────────────────────────────────

    /// Harvest time-series data from `bd history` across all issues.
    ///
    /// Builds daily snapshots (open/closed/in_progress counts per day),
    /// lead time samples for closed issues, and current aggregate stats.
    pub async fn harvest_velocity_data(&self) -> Result<VelocityData> {
        use chrono::{NaiveDate, Utc};

        let all_tasks = self.list_all().await?;
        let current_stats = self.stats().await?;
        let epic_progress = self.epic_status().await.unwrap_or_default();

        // (date, issue_id, new_status) — one entry per status transition
        let mut transitions: Vec<(NaiveDate, String, String)> = Vec::new();
        let mut lead_times: Vec<LeadTimeSample> = Vec::new();
        let mut earliest_date: Option<NaiveDate> = None;

        for task in &all_tasks {
            let history = match self.get_history(&task.id).await {
                Ok(h) if !h.is_empty() => h,
                _ => {
                    // No history available — seed from the task's current state
                    if let Some(ref ca) = task.created_at {
                        if let Some(d) = parse_iso_date(ca) {
                            transitions.push((d, task.id.clone(), task.status.clone()));
                            if earliest_date.map_or(true, |e| d < e) {
                                earliest_date = Some(d);
                            }
                        }
                    }
                    continue;
                }
            };

            // Sort chronologically (bd returns newest-first)
            let mut entries = history;
            entries.sort_by(|a, b| a.commit_date.cmp(&b.commit_date));

            // Walk entries, recording only actual status transitions
            let mut prev_status: Option<String> = None;
            let mut closed_at_str: Option<String> = None;

            for entry in &entries {
                let status = entry.issue.status.clone().unwrap_or_default();

                if let Some(ref ca) = entry.issue.closed_at {
                    closed_at_str = Some(ca.clone());
                }

                if prev_status.as_ref() != Some(&status) {
                    if let Some(d) = parse_iso_date(&entry.commit_date) {
                        transitions.push((d, task.id.clone(), status.clone()));
                        if earliest_date.map_or(true, |e| d < e) {
                            earliest_date = Some(d);
                        }
                    }
                    prev_status = Some(status);
                }
            }

            // Compute lead time for closed issues
            if task.status == "closed" {
                if let Some(hours) =
                    compute_lead_time_hours(task.created_at.as_deref(), closed_at_str.as_deref())
                {
                    lead_times.push(LeadTimeSample {
                        issue_id: task.id.clone(),
                        created_at: task.created_at.clone().unwrap_or_default(),
                        closed_at: closed_at_str.unwrap_or_default(),
                        lead_time_hours: hours,
                    });
                }
            }
        }

        let today = Utc::now().date_naive();
        let snapshots = build_daily_snapshots(&mut transitions, earliest_date, today);

        Ok(VelocityData {
            snapshots,
            lead_times,
            current_stats,
            epic_progress,
        })
    }

    /// Harvest velocity data and compute display-ready metrics.
    pub async fn compute_velocity_metrics(&self) -> Result<VelocityMetrics> {
        use chrono::{NaiveDate, Utc};

        let data = self.harvest_velocity_data().await?;
        let today = Utc::now().date_naive();

        // Group snapshots by ISO week to get closed-per-week for last 8 weeks
        let mut closed_per_week: std::collections::BTreeMap<NaiveDate, u64> =
            std::collections::BTreeMap::new();
        let mut created_per_week: std::collections::BTreeMap<NaiveDate, u64> =
            std::collections::BTreeMap::new();

        // Walk daily snapshots and bucket by week-start (Monday)
        let mut prev_closed: u64 = 0;
        let mut prev_open: u64 = 0;
        for snap in &data.snapshots {
            if let Ok(d) = NaiveDate::parse_from_str(&snap.date, "%Y-%m-%d") {
                let ws = week_start_naive(d);
                // Closed delta for this day
                if snap.closed > prev_closed {
                    *closed_per_week.entry(ws).or_insert(0) += snap.closed - prev_closed;
                }
                // Created delta ~ open + closed growth
                let total_now = snap.open + snap.in_progress + snap.closed;
                let total_prev = prev_open + prev_closed;
                if total_now > total_prev {
                    *created_per_week.entry(ws).or_insert(0) += total_now - total_prev;
                }
                prev_closed = snap.closed;
                prev_open = snap.open + snap.in_progress;
            }
        }

        // Build weekly_throughput: last 8 weeks (oldest first)
        let this_week = week_start_naive(today);
        let mut weekly_throughput: Vec<u64> = Vec::with_capacity(8);
        for i in (1..=8).rev() {
            let w = this_week - chrono::Duration::weeks(i);
            weekly_throughput.push(closed_per_week.get(&w).copied().unwrap_or(0));
        }

        // 4-week rolling average
        let recent_4: u64 = weekly_throughput.iter().rev().take(4).sum();
        let throughput_avg = recent_4 as f64 / 4.0;

        // Backlog delta: net change over last 4 weeks
        let mut backlog_delta: i64 = 0;
        for i in 1..=4 {
            let w = this_week - chrono::Duration::weeks(i);
            let created = created_per_week.get(&w).copied().unwrap_or(0) as i64;
            let closed = closed_per_week.get(&w).copied().unwrap_or(0) as i64;
            backlog_delta += created - closed;
        }

        // Lead time stats (all samples)
        let mut lt_hours: Vec<f64> = data.lead_times.iter().map(|s| s.lead_time_hours).collect();
        lt_hours.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let avg_lead_time_hours = if lt_hours.is_empty() {
            0.0
        } else {
            lt_hours.iter().sum::<f64>() / lt_hours.len() as f64
        };
        let p90_lead_time_hours = if lt_hours.is_empty() {
            0.0
        } else {
            let idx = ((lt_hours.len() as f64 * 0.9).ceil() as usize).min(lt_hours.len()) - 1;
            lt_hours[idx]
        };

        // Prev period lead time (for trend arrow) — split samples at midpoint
        let mid = lt_hours.len() / 2;
        let prev_avg_lead_time_hours = if mid == 0 {
            avg_lead_time_hours
        } else {
            lt_hours[..mid].iter().sum::<f64>() / mid as f64
        };

        // Epic burndown
        let epic_burndown: Vec<(String, String, f64)> = data
            .epic_progress
            .iter()
            .map(|e| (e.id.clone(), e.title.clone(), e.progress_pct))
            .collect();

        Ok(VelocityMetrics {
            weekly_throughput,
            throughput_avg,
            backlog_delta,
            avg_lead_time_hours,
            p90_lead_time_hours,
            prev_avg_lead_time_hours,
            epic_burndown,
        })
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

    // ── Stale Issue Detection ─────────────────────────────────────────────────

    /// Return issues not updated within `threshold_days`, classified by severity.
    ///
    /// Wraps `bd stale --days <threshold> --json` and enriches each result with
    /// a severity classification: warning (>7d), stale (>14d), abandoned (>30d).
    pub async fn list_stale(&self, threshold_days: u32) -> Result<Vec<StaleTask>> {
        let days_str = threshold_days.to_string();
        let raw = self
            .run_bd(&["stale", "--days", &days_str, "--limit", "0", "--json"])
            .await
            .context("bd stale failed")?;

        let tasks: Vec<Task> =
            serde_json::from_str(&raw).context("failed to parse bd stale output")?;

        let now = chrono::Utc::now();

        let stale_tasks = tasks
            .into_iter()
            .map(|t| {
                let last_activity = t.updated_at.as_deref().unwrap_or("");
                let staleness_days = chrono::DateTime::parse_from_rfc3339(last_activity)
                    .map(|dt| (now - dt.with_timezone(&chrono::Utc)).num_days().max(0) as u32)
                    .unwrap_or(threshold_days);

                let severity = StaleSeverity::from_days(staleness_days);

                StaleTask {
                    id: t.id,
                    title: t.title,
                    status: t.status,
                    priority: t.priority,
                    issue_type: t.issue_type,
                    owner: t.owner,
                    staleness_days,
                    last_activity_date: last_activity.to_string(),
                    severity,
                }
            })
            .collect();

        Ok(stale_tasks)
    }

    /// Generate actionable triage suggestions for stale/neglected tasks.
    ///
    /// Rules:
    /// - **Close**: blocked tasks with no path forward (blocked + abandoned)
    /// - **Defer**: low priority (≥3) tasks untouched for >14 days
    /// - **Reassign**: in-progress tasks where the owner has been inactive (>30 days)
    pub async fn get_triage_suggestions(&self) -> Result<Vec<TriageSuggestion>> {
        // Fetch all stale tasks with a 7-day threshold (captures warning and above)
        let stale = self.list_stale(7).await?;
        let mut suggestions = Vec::new();

        for task in &stale {
            let action_and_reason = match task.status.as_str() {
                "blocked" if task.severity == StaleSeverity::Abandoned => {
                    Some((
                        TriageAction::Close,
                        "Blocked for 30+ days with no progress — likely no path forward".into(),
                    ))
                }
                "blocked" if task.severity == StaleSeverity::Stale => {
                    Some((
                        TriageAction::Close,
                        "Blocked for 14+ days — consider closing or removing blocker".into(),
                    ))
                }
                "open" if task.priority.unwrap_or(0) >= 3 && task.staleness_days >= 14 => {
                    Some((
                        TriageAction::Defer,
                        format!(
                            "Low priority (P{}) and untouched for {} days",
                            task.priority.unwrap_or(0),
                            task.staleness_days
                        ),
                    ))
                }
                "in_progress" if task.staleness_days >= 30 => {
                    Some((
                        TriageAction::Reassign,
                        format!(
                            "In progress but no activity for {} days — owner may be inactive",
                            task.staleness_days
                        ),
                    ))
                }
                "in_progress" if task.staleness_days >= 14 => {
                    Some((
                        TriageAction::Reassign,
                        format!(
                            "In progress with no updates for {} days — may need reassignment",
                            task.staleness_days
                        ),
                    ))
                }
                "open" if task.staleness_days >= 30 => {
                    Some((
                        TriageAction::Close,
                        format!(
                            "Open and untouched for {} days — may no longer be relevant",
                            task.staleness_days
                        ),
                    ))
                }
                _ => None,
            };

            if let Some((action, reason)) = action_and_reason {
                suggestions.push(TriageSuggestion {
                    task_id: task.id.clone(),
                    title: task.title.clone(),
                    action,
                    reason,
                    staleness_days: task.staleness_days,
                    last_activity_date: task.last_activity_date.clone(),
                    severity: task.severity.clone(),
                });
            }
        }

        // Sort by staleness_days descending (most urgent first)
        suggestions.sort_by(|a, b| b.staleness_days.cmp(&a.staleness_days));

        Ok(suggestions)
    }

    // ── Critical Path Engine ─────────────────────────────────────────────────

    /// Build the full dependency graph from all tasks + DOT blocking edges.
    pub async fn build_dep_graph(&self) -> Result<DepGraph> {
        let tasks = self.list_all().await?;
        let dot = self.graph_dot(None).await.unwrap_or_default();

        let mut graph = DepGraph::new();

        for task in &tasks {
            graph.add_node(TaskNode {
                id: task.id.clone(),
                title: task.title.clone(),
                status: task.status.clone(),
                priority: task.priority,
            });
        }

        for (blocker, blocked) in critical_path::parse_blocking_edges_from_dot(&dot) {
            graph.add_blocking_edge(&blocker, &blocked);
        }

        Ok(graph)
    }

    /// Compute impact scores and critical path in one pass (shared graph build).
    pub async fn compute_impact_data(
        &self,
    ) -> Result<(HashMap<String, f64>, HashSet<String>)> {
        let graph = self.build_dep_graph().await?;
        let scores = critical_path::compute_impact_scores(&graph);
        let (_, cp_set) = critical_path::compute_critical_path(&graph);

        let score_map: HashMap<String, f64> =
            scores.into_iter().map(|(id, s)| (id, s.score)).collect();

        Ok((score_map, cp_set))
    }

    /// Get ready tasks ranked by impact score descending.
    pub async fn list_ready_ranked(&self) -> Result<Vec<RankedTask>> {
        let graph = self.build_dep_graph().await?;
        let scores = critical_path::compute_impact_scores(&graph);
        let (_, cp_set) = critical_path::compute_critical_path(&graph);
        let ready = self.list_ready().await?;

        let mut ranked: Vec<RankedTask> = ready
            .into_iter()
            .map(|t| {
                let score = scores.get(&t.id).map(|s| s.score).unwrap_or(0.0);
                RankedTask {
                    id: t.id.clone(),
                    title: t.title,
                    status: t.status,
                    priority: t.priority,
                    impact_score: score,
                    on_critical_path: cp_set.contains(&t.id),
                }
            })
            .collect();

        ranked.sort_by(|a, b| {
            b.impact_score
                .partial_cmp(&a.impact_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Ok(ranked)
    }

    /// Get top bottleneck tasks ranked by impact score.
    pub async fn get_bottlenecks(&self) -> Result<Vec<Bottleneck>> {
        let graph = self.build_dep_graph().await?;
        let scores = critical_path::compute_impact_scores(&graph);
        Ok(critical_path::compute_bottlenecks(&graph, &scores, 10))
    }

    /// Get the critical path chain (ordered task IDs).
    pub async fn get_critical_path(&self) -> Result<Vec<String>> {
        let graph = self.build_dep_graph().await?;
        let (path, _) = critical_path::compute_critical_path(&graph);
        Ok(path)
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
    BeadsClient::current_dir()?.get_history(id).await
}

pub async fn harvest_velocity_data() -> Result<VelocityData> {
    BeadsClient::current_dir()?.harvest_velocity_data().await
}

pub async fn compute_velocity_metrics() -> Result<VelocityMetrics> {
    BeadsClient::current_dir()?.compute_velocity_metrics().await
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

/// Compute impact scores + critical path set for TUI.
pub async fn compute_impact_data() -> Result<(HashMap<String, f64>, HashSet<String>)> {
    BeadsClient::current_dir()?.compute_impact_data().await
}

pub async fn list_ready_ranked() -> Result<Vec<RankedTask>> {
    BeadsClient::current_dir()?.list_ready_ranked().await
}

pub async fn get_bottlenecks() -> Result<Vec<Bottleneck>> {
    BeadsClient::current_dir()?.get_bottlenecks().await
}

pub async fn get_critical_path() -> Result<Vec<String>> {
    BeadsClient::current_dir()?.get_critical_path().await
}

// ── Pure helpers for velocity data (testable without async/bd) ────────────────

/// Return the Monday of the ISO week containing `d`.
fn week_start_naive(d: chrono::NaiveDate) -> chrono::NaiveDate {
    use chrono::Datelike;
    d - chrono::Duration::days(d.weekday().num_days_from_monday() as i64)
}

/// Parse an ISO 8601 / RFC 3339 timestamp to a `NaiveDate`.
fn parse_iso_date(s: &str) -> Option<chrono::NaiveDate> {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.date_naive())
}

/// Compute lead time in hours between two ISO 8601 timestamps.
/// Returns `None` if either timestamp fails to parse.
fn compute_lead_time_hours(created_at: Option<&str>, closed_at: Option<&str>) -> Option<f64> {
    let created = chrono::DateTime::parse_from_rfc3339(created_at?).ok()?;
    let closed = chrono::DateTime::parse_from_rfc3339(closed_at?).ok()?;
    let hours = closed.signed_duration_since(created).num_minutes() as f64 / 60.0;
    Some(hours.max(0.0))
}

/// Build daily snapshots by replaying (date, issue_id, status) transitions.
///
/// `transitions` is sorted in place. One `DailySnapshot` per day from the
/// earliest transition date (or `earliest_hint`) through `end_date`.
fn build_daily_snapshots(
    transitions: &mut Vec<(chrono::NaiveDate, String, String)>,
    earliest_hint: Option<chrono::NaiveDate>,
    end_date: chrono::NaiveDate,
) -> Vec<DailySnapshot> {
    transitions.sort_by_key(|(d, _, _)| *d);

    let start = transitions
        .first()
        .map(|(d, _, _)| *d)
        .or(earliest_hint)
        .unwrap_or(end_date);

    let mut issue_status: HashMap<String, String> = HashMap::new();
    let mut snapshots: Vec<DailySnapshot> = Vec::new();
    let mut idx = 0;

    let mut day = start;
    while day <= end_date {
        while idx < transitions.len() && transitions[idx].0 <= day {
            let (_, ref id, ref status) = transitions[idx];
            issue_status.insert(id.clone(), status.clone());
            idx += 1;
        }

        let (mut open, mut closed, mut in_progress) = (0u64, 0u64, 0u64);
        for status in issue_status.values() {
            match status.as_str() {
                "closed" => closed += 1,
                "in_progress" => in_progress += 1,
                _ => open += 1,
            }
        }

        snapshots.push(DailySnapshot {
            date: day.format("%Y-%m-%d").to_string(),
            open,
            closed,
            in_progress,
        });

        day = day.succ_opt().unwrap_or(day);
        if day == start && snapshots.len() > 1 {
            break;
        }
    }

    snapshots
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn test_parse_iso_date_full_timestamp() {
        assert_eq!(
            parse_iso_date("2026-03-17T05:53:50Z"),
            Some(d(2026, 3, 17))
        );
    }

    #[test]
    fn test_parse_iso_date_with_fractional_seconds() {
        assert_eq!(
            parse_iso_date("2026-03-17T05:55:27.908Z"),
            Some(d(2026, 3, 17))
        );
    }

    #[test]
    fn test_parse_iso_date_invalid() {
        assert_eq!(parse_iso_date("not-a-date"), None);
    }

    #[test]
    fn test_compute_lead_time_hours() {
        let hours = compute_lead_time_hours(
            Some("2026-03-15T10:00:00Z"),
            Some("2026-03-17T10:00:00Z"),
        );
        assert_eq!(hours, Some(48.0));
    }

    #[test]
    fn test_compute_lead_time_hours_partial() {
        let hours = compute_lead_time_hours(
            Some("2026-03-17T10:00:00Z"),
            Some("2026-03-17T11:30:00Z"),
        );
        assert_eq!(hours, Some(1.5));
    }

    #[test]
    fn test_compute_lead_time_none_on_missing() {
        assert_eq!(compute_lead_time_hours(None, Some("2026-03-17T10:00:00Z")), None);
        assert_eq!(compute_lead_time_hours(Some("2026-03-17T10:00:00Z"), None), None);
    }

    #[test]
    fn test_compute_lead_time_clamps_negative() {
        // closed_at before created_at (anomalous data) → clamped to 0
        let hours = compute_lead_time_hours(
            Some("2026-03-17T12:00:00Z"),
            Some("2026-03-17T10:00:00Z"),
        );
        assert_eq!(hours, Some(0.0));
    }

    #[test]
    fn test_build_daily_snapshots_single_day() {
        let end = d(2026, 3, 17);
        let mut transitions = vec![
            (d(2026, 3, 17), "A".into(), "open".into()),
            (d(2026, 3, 17), "B".into(), "in_progress".into()),
        ];

        let snaps = build_daily_snapshots(&mut transitions, None, end);
        assert_eq!(snaps.len(), 1);
        assert_eq!(snaps[0].date, "2026-03-17");
        assert_eq!(snaps[0].open, 1);
        assert_eq!(snaps[0].in_progress, 1);
        assert_eq!(snaps[0].closed, 0);
    }

    #[test]
    fn test_build_daily_snapshots_multi_day() {
        let end = d(2026, 3, 19);
        let mut transitions = vec![
            (d(2026, 3, 17), "A".into(), "open".into()),
            (d(2026, 3, 17), "B".into(), "open".into()),
            (d(2026, 3, 18), "A".into(), "in_progress".into()),
            (d(2026, 3, 19), "A".into(), "closed".into()),
        ];

        let snaps = build_daily_snapshots(&mut transitions, None, end);
        assert_eq!(snaps.len(), 3);

        // Day 1: A=open, B=open
        assert_eq!(snaps[0].open, 2);
        assert_eq!(snaps[0].in_progress, 0);
        assert_eq!(snaps[0].closed, 0);

        // Day 2: A=in_progress, B=open
        assert_eq!(snaps[1].open, 1);
        assert_eq!(snaps[1].in_progress, 1);
        assert_eq!(snaps[1].closed, 0);

        // Day 3: A=closed, B=open
        assert_eq!(snaps[2].open, 1);
        assert_eq!(snaps[2].in_progress, 0);
        assert_eq!(snaps[2].closed, 1);
    }

    #[test]
    fn test_build_daily_snapshots_empty() {
        let end = d(2026, 3, 17);
        let mut transitions = vec![];
        let snaps = build_daily_snapshots(&mut transitions, None, end);
        // No transitions → single day with all zeros
        assert_eq!(snaps.len(), 1);
        assert_eq!(snaps[0].open, 0);
    }

    #[test]
    fn test_build_daily_snapshots_status_categories() {
        let end = d(2026, 3, 17);
        let mut transitions = vec![
            (d(2026, 3, 17), "A".into(), "blocked".into()),
            (d(2026, 3, 17), "B".into(), "deferred".into()),
            (d(2026, 3, 17), "C".into(), "closed".into()),
            (d(2026, 3, 17), "D".into(), "in_progress".into()),
        ];

        let snaps = build_daily_snapshots(&mut transitions, None, end);
        assert_eq!(snaps.len(), 1);
        // blocked + deferred → open bucket
        assert_eq!(snaps[0].open, 2);
        assert_eq!(snaps[0].closed, 1);
        assert_eq!(snaps[0].in_progress, 1);
    }

    #[test]
    fn test_build_daily_snapshots_same_issue_transitions() {
        // Issue transitions multiple times on the same day — last wins
        let end = d(2026, 3, 17);
        let mut transitions = vec![
            (d(2026, 3, 17), "A".into(), "open".into()),
            (d(2026, 3, 17), "A".into(), "in_progress".into()),
            (d(2026, 3, 17), "A".into(), "closed".into()),
        ];

        let snaps = build_daily_snapshots(&mut transitions, None, end);
        assert_eq!(snaps.len(), 1);
        assert_eq!(snaps[0].closed, 1);
        assert_eq!(snaps[0].open, 0);
        assert_eq!(snaps[0].in_progress, 0);
    }
}
