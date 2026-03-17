use anyhow::{Context, Result};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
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
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub closed_at: Option<String>,
    pub assignee: Option<String>,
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
    pub assignee: Option<String>,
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

// ── Dependency management ─────────────────────────────────────────────────────

/// List dependencies of a task.
/// direction: "up" (dependents), "down" (dependencies), or "both"
pub async fn dep_list(dir: &str, id: &str, direction: &str) -> Result<serde_json::Value> {
    let raw = run_bd(dir, &["dep", "list", id, "--direction", direction, "--json"])
        .await
        .with_context(|| format!("bd dep list {} failed", id))?;
    serde_json::from_str(&raw).context("failed to parse bd dep list output")
}

/// Get the dependency tree for a task.
pub async fn dep_tree(
    dir: &str,
    id: &str,
    direction: &str,
    max_depth: Option<u32>,
) -> Result<serde_json::Value> {
    let depth_str;
    let mut args = vec!["dep", "tree", id, "--direction", direction, "--json"];
    if let Some(d) = max_depth {
        depth_str = d.to_string();
        args.push("--max-depth");
        args.push(&depth_str);
    }
    let raw = run_bd(dir, &args)
        .await
        .with_context(|| format!("bd dep tree {} failed", id))?;
    serde_json::from_str(&raw).context("failed to parse bd dep tree output")
}

/// Add a dependency between two tasks.
pub async fn dep_add(dir: &str, issue_id: &str, target_id: &str, dep_type: &str) -> Result<()> {
    run_bd(dir, &["dep", "add", issue_id, target_id, "--type", dep_type])
        .await
        .with_context(|| format!("bd dep add {} {} failed", issue_id, target_id))?;
    Ok(())
}

/// Remove a dependency from a task.
pub async fn dep_remove(dir: &str, issue_id: &str, dep_id: &str) -> Result<()> {
    run_bd(dir, &["dep", "remove", issue_id, dep_id])
        .await
        .with_context(|| format!("bd dep remove {} {} failed", issue_id, dep_id))?;
    Ok(())
}

/// Detect cycles in the dependency graph.
pub async fn dep_cycles(dir: &str) -> Result<serde_json::Value> {
    let raw = run_bd(dir, &["dep", "cycles", "--json"])
        .await
        .context("bd dep cycles failed")?;
    serde_json::from_str(&raw).context("failed to parse bd dep cycles output")
}

// ── Graph ─────────────────────────────────────────────────────────────────────

/// Graph node for JSON API response
#[derive(Debug, Clone, serde::Serialize)]
pub struct GraphNode {
    pub id: String,
    pub title: String,
    pub status: String,
    pub priority: Option<i64>,
    #[serde(rename = "type")]
    pub issue_type: Option<String>,
    pub parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_center: Option<bool>,
}

/// Graph edge for JSON API response
#[derive(Debug, Clone, serde::Serialize)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
    #[serde(rename = "type")]
    pub dep_type: String,
}

/// Full graph data response
#[derive(Debug, Clone, serde::Serialize)]
pub struct GraphData {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub center: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<u32>,
}

/// Build full project graph: all tasks as nodes, parent-child edges from task.parent field.
pub async fn build_full_graph(dir: &str) -> Result<GraphData> {
    let tasks = list_tasks(dir, None, None).await?;

    let nodes = tasks
        .iter()
        .map(|t| GraphNode {
            id: t.id.clone(),
            title: t.title.clone(),
            status: t.status.clone(),
            priority: t.priority,
            issue_type: t.issue_type.clone(),
            parent: t.parent.clone(),
            is_center: None,
        })
        .collect();

    let edges = tasks
        .iter()
        .filter_map(|t| {
            t.parent.as_ref().map(|parent| GraphEdge {
                source: parent.clone(),
                target: t.id.clone(),
                dep_type: "parent-child".to_string(),
            })
        })
        .collect();

    Ok(GraphData {
        nodes,
        edges,
        center: None,
        depth: None,
    })
}

/// Build centered graph for a task: BFS up to `depth` hops.
/// depth=0 means unlimited (capped at 3 internally).
pub async fn build_centered_graph(
    dir: &str,
    id: &str,
    depth: u32,
    direction: &str,
) -> Result<GraphData> {
    use std::collections::{HashMap, HashSet, VecDeque};

    let max_depth = if depth == 0 { 3 } else { depth.min(3) };
    let mut nodes: HashMap<String, GraphNode> = HashMap::new();
    let mut edges: Vec<GraphEdge> = Vec::new();
    let mut edge_keys: HashSet<(String, String, String)> = HashSet::new();
    let mut queue: VecDeque<(String, u32)> = VecDeque::new();
    let mut visited: HashSet<String> = HashSet::new();

    queue.push_back((id.to_string(), 0));

    while let Some((current_id, current_depth)) = queue.pop_front() {
        if visited.contains(&current_id) {
            continue;
        }
        visited.insert(current_id.clone());

        let detail = match get_detail(dir, &current_id).await {
            Ok(d) => d,
            Err(_) => continue,
        };

        let is_center = current_id == id;
        nodes.insert(
            current_id.clone(),
            GraphNode {
                id: detail.id.clone(),
                title: detail.title.clone(),
                status: detail.status.clone(),
                priority: detail.priority,
                issue_type: detail.issue_type.clone(),
                parent: detail.parent.clone(),
                is_center: if is_center { Some(true) } else { None },
            },
        );

        // Parent-child edge
        if let Some(ref parent_id) = detail.parent {
            if direction == "up" || direction == "both" {
                let key = (parent_id.clone(), current_id.clone(), "parent-child".to_string());
                if edge_keys.insert(key) {
                    edges.push(GraphEdge {
                        source: parent_id.clone(),
                        target: current_id.clone(),
                        dep_type: "parent-child".to_string(),
                    });
                }
                if !visited.contains(parent_id) && current_depth < max_depth {
                    queue.push_back((parent_id.clone(), current_depth + 1));
                }
            }
        }

        // Dep edges from dependencies field
        if let Some(deps) = detail.dependencies {
            for dep in deps {
                // In TaskDetail.dependencies:
                // "parent-child" = dep.id is parent of current
                // "blocks" = dep.id blocks current
                // Both: source = dep.id, target = current_id
                let (src, tgt) = (dep.id.clone(), current_id.clone());
                let dir_ok = match direction {
                    "up" => true,   // dep → center is "up" direction
                    "down" => false, // dependencies come FROM others, not going down
                    _ => true,
                };
                if dir_ok {
                    let key = (src.clone(), tgt.clone(), dep.dependency_type.clone());
                    if edge_keys.insert(key) {
                        edges.push(GraphEdge {
                            source: src.clone(),
                            target: tgt.clone(),
                            dep_type: dep.dependency_type.clone(),
                        });
                    }
                    if !nodes.contains_key(&dep.id) && !visited.contains(&dep.id) {
                        // Add minimal node for dep (will be enriched if visited)
                        nodes.insert(
                            dep.id.clone(),
                            GraphNode {
                                id: dep.id.clone(),
                                title: dep.title.clone().unwrap_or_else(|| dep.id.clone()),
                                status: dep
                                    .status
                                    .clone()
                                    .unwrap_or_else(|| "unknown".to_string()),
                                priority: dep.priority,
                                issue_type: None,
                                parent: None,
                                is_center: None,
                            },
                        );
                        if current_depth < max_depth {
                            queue.push_back((dep.id.clone(), current_depth + 1));
                        }
                    }
                }
            }
        }
    }

    Ok(GraphData {
        nodes: nodes.into_values().collect(),
        edges,
        center: Some(id.to_string()),
        depth: Some(max_depth),
    })
}

/// Build structured graph JSON from task list + DOT edge parsing.
/// For full graph: id=None; for scoped graph: id=Some("issue-id")
#[allow(dead_code)]
pub async fn graph_json(dir: &str, id: Option<&str>) -> Result<GraphData> {
    // Get nodes from task list
    let raw_list = run_bd(dir, &["list", "--limit", "0", "--json"]).await?;
    let all_tasks: Vec<Task> = serde_json::from_str(&raw_list)
        .context("failed to parse task list for graph")?;

    // Get DOT output to extract edges
    let dot = graph_dot(dir, id).await.unwrap_or_default();

    // Parse edges from DOT: lines like `"source" -> "target" [...]`
    let mut edges: Vec<GraphEdge> = Vec::new();
    let mut edge_ids: std::collections::HashSet<String> = std::collections::HashSet::new();

    for line in dot.lines() {
        let line = line.trim();
        if let Some(arrow_pos) = line.find("->") {
            let left  = line[..arrow_pos].trim().trim_matches('"');
            let right = &line[arrow_pos + 2..];
            // right may be `"target" [label="..."]` or just `"target"`
            let target_end = right.find('[').unwrap_or(right.len());
            let target = right[..target_end].trim().trim_matches('"').trim_matches(';');

            if left.is_empty() || target.is_empty() {
                continue;
            }

            // Determine edge type from label attribute
            let dep_type = if line.contains("label=\"blocks\"") {
                "blocks"
            } else if line.contains("label=\"parent") || line.contains("label=\"child") {
                "parent-child"
            } else {
                "related"
            };

            let key = format!("{}:{}->{}", dep_type, left, target);
            if edge_ids.insert(key) {
                edges.push(GraphEdge {
                    source: left.to_string(),
                    target: target.to_string(),
                    dep_type: dep_type.to_string(),
                });
                edge_ids.insert(format!("node:{}", left));
                edge_ids.insert(format!("node:{}", target));
            }
        }
    }

    // Also add parent-child edges from task parent fields
    for t in &all_tasks {
        if let Some(ref parent) = t.parent {
            let key = format!("parent-child:{}->{}", parent, t.id);
            if edge_ids.insert(key) {
                edges.push(GraphEdge {
                    source: parent.clone(),
                    target: t.id.clone(),
                    dep_type: "parent-child".to_string(),
                });
            }
        }
    }

    // Determine node set: if scoped, only include nodes reachable from DOT; else all
    let node_ids: std::collections::HashSet<String> = if id.is_some() {
        edges.iter()
            .flat_map(|e| [e.source.clone(), e.target.clone()])
            .chain(id.map(|s| s.to_string()))
            .collect()
    } else {
        all_tasks.iter().map(|t| t.id.clone()).collect()
    };

    let nodes: Vec<GraphNode> = all_tasks
        .into_iter()
        .filter(|t| node_ids.contains(&t.id))
        .map(|t| GraphNode {
            id: t.id,
            title: t.title,
            status: t.status,
            priority: t.priority,
            issue_type: t.issue_type,
            parent: t.parent,
            is_center: None,
        })
        .collect();

    Ok(GraphData {
        nodes,
        edges,
        center: id.map(|s| s.to_string()),
        depth: None,
    })
}

/// Return the self-contained D3.js HTML page for the full graph or a specific issue.
pub async fn graph_html(dir: &str, id: Option<&str>) -> Result<String> {
    let mut args = vec!["graph"];
    if let Some(id) = id {
        args.push(id);
    } else {
        args.push("--all");
    }
    args.push("--html");
    run_bd(dir, &args).await
}

/// Return Graphviz DOT format for the full graph or a specific issue.
pub async fn graph_dot(dir: &str, id: Option<&str>) -> Result<String> {
    let mut args = vec!["graph"];
    if let Some(id) = id {
        args.push(id);
    } else {
        args.push("--all");
    }
    args.push("--dot");
    run_bd(dir, &args).await
}

// ── Task CRUD ─────────────────────────────────────────────────────────────────

/// Create a new task. Returns the new task ID string.
pub async fn create_task(
    dir: &str,
    title: &str,
    issue_type: Option<&str>,
    priority: Option<u8>,
    parent: Option<&str>,
    description: Option<&str>,
    labels: &[String],
) -> Result<String> {
    let prio_str = priority.map(|p| p.to_string());
    let mut args = vec!["create", title];
    if let Some(t) = issue_type                  { args.extend_from_slice(&["-t", t]); }
    if let Some(ref p) = prio_str                { args.extend_from_slice(&["-p", p]); }
    if let Some(par) = parent                    { args.extend_from_slice(&["--parent", par]); }
    if let Some(d) = description                 { args.extend_from_slice(&["--description", d]); }
    for l in labels                              { args.extend_from_slice(&["--label", l.as_str()]); }
    args.push("--json");

    let raw = run_bd(dir, &args).await.context("bd create failed")?;
    // bd create --json returns the new task object; extract the id
    #[derive(serde::Deserialize)]
    struct Created { id: String }
    let c: Created = serde_json::from_str(&raw).context("failed to parse bd create output")?;
    Ok(c.id)
}

/// Update an existing task. Only provided fields are updated.
pub async fn update_task(
    dir: &str,
    id: &str,
    title: Option<&str>,
    priority: Option<u8>,
    status: Option<&str>,
    issue_type: Option<&str>,
    assignee: Option<&str>,
    description: Option<&str>,
    notes: Option<&str>,
) -> Result<()> {
    let prio_str = priority.map(|p| p.to_string());
    let mut args = vec!["update", id];
    if let Some(t) = title                       { args.extend_from_slice(&["--title", t]); }
    if let Some(ref p) = prio_str                { args.extend_from_slice(&["-p", p]); }
    if let Some(s) = status                      { args.extend_from_slice(&["--status", s]); }
    if let Some(t) = issue_type                  { args.extend_from_slice(&["--type", t]); }
    if let Some(a) = assignee                    { args.extend_from_slice(&["--assignee", a]); }
    if let Some(d) = description                 { args.extend_from_slice(&["--description", d]); }
    if let Some(n) = notes                       { args.extend_from_slice(&["--notes", n]); }
    run_bd(dir, &args).await.with_context(|| format!("bd update {} failed", id))?;
    Ok(())
}

/// Claim a task (set status=in_progress + assignee=self).
pub async fn claim_task(dir: &str, id: &str) -> Result<()> {
    run_bd(dir, &["update", id, "--claim"])
        .await
        .with_context(|| format!("bd update --claim {} failed", id))?;
    Ok(())
}

/// Close a task with an optional reason string.
pub async fn close_task(dir: &str, id: &str, reason: Option<&str>) -> Result<()> {
    let mut args = vec!["close", id];
    if let Some(r) = reason { args.extend_from_slice(&["--reason", r]); }
    run_bd(dir, &args).await.with_context(|| format!("bd close {} failed", id))?;
    Ok(())
}

/// Reopen a closed task.
pub async fn reopen_task(dir: &str, id: &str) -> Result<()> {
    run_bd(dir, &["reopen", id])
        .await
        .with_context(|| format!("bd reopen {} failed", id))?;
    Ok(())
}

// ── Stats ─────────────────────────────────────────────────────────────────────

#[derive(serde::Serialize)]
pub struct DbStats {
    pub total:               u64,
    pub open:                u64,
    pub in_progress:         u64,
    pub blocked:             u64,
    pub closed:              u64,
    pub deferred:            u64,
    pub ready:               u64,
    pub avg_lead_time_hours: f64,
}

/// Get aggregate task counts via bd status --json.
pub async fn get_stats(dir: &str) -> Result<DbStats> {
    let raw = run_bd(dir, &["status", "--json"]).await.context("bd status failed")?;
    // bd status --json returns {"summary": {...}}
    let v: serde_json::Value = serde_json::from_str(&raw).context("failed to parse bd status output")?;
    let s = &v["summary"];
    Ok(DbStats {
        total:               s["total_issues"].as_u64().unwrap_or(0),
        open:                s["open_issues"].as_u64().unwrap_or(0),
        in_progress:         s["in_progress_issues"].as_u64().unwrap_or(0),
        blocked:             s["blocked_issues"].as_u64().unwrap_or(0),
        closed:              s["closed_issues"].as_u64().unwrap_or(0),
        deferred:            s["deferred_issues"].as_u64().unwrap_or(0),
        ready:               s["ready_issues"].as_u64().unwrap_or(0),
        avg_lead_time_hours: s["average_lead_time_hours"].as_f64().unwrap_or(0.0),
    })
}

/// Count tasks grouped by a field (status|priority|type|assignee).
/// Returns a map of group_name → count.
pub async fn count_by(dir: &str, group_by: &str) -> Result<serde_json::Value> {
    let flag = match group_by {
        "priority" => "--by-priority",
        "type"     => "--by-type",
        "assignee" => "--by-assignee",
        "label"    => "--by-label",
        _          => "--by-status",
    };
    let raw = run_bd(dir, &["count", flag, "--json"])
        .await
        .context("bd count failed")?;
    // bd count returns {"total":N,"groups":[{"group":"x","count":N},...]}
    // Convert to flat map for frontend convenience
    let v: serde_json::Value = serde_json::from_str(&raw).context("failed to parse bd count output")?;
    let mut map = serde_json::Map::new();
    if let Some(groups) = v["groups"].as_array() {
        for g in groups {
            if let (Some(k), Some(c)) = (g["group"].as_str(), g["count"].as_u64()) {
                map.insert(k.to_string(), serde_json::Value::Number(c.into()));
            }
        }
    }
    Ok(serde_json::Value::Object(map))
}

/// Get epic progress summary.
/// Returns array of {id, title, total_children, closed_children, progress_pct}
pub async fn epic_status(dir: &str) -> Result<serde_json::Value> {
    let raw = run_bd(dir, &["epic", "status", "--json"])
        .await
        .context("bd epic status failed")?;
    // bd epic status --json returns [{epic: {...}, total_children, closed_children}, ...]
    let arr: Vec<serde_json::Value> = serde_json::from_str(&raw)
        .context("failed to parse bd epic status output")?;
    let result: Vec<serde_json::Value> = arr.into_iter().map(|e| {
        let total  = e["total_children"].as_u64().unwrap_or(0);
        let closed = e["closed_children"].as_u64().unwrap_or(0);
        let pct    = if total > 0 { closed as f64 / total as f64 * 100.0 } else { 0.0 };
        serde_json::json!({
            "id":              e["epic"]["id"],
            "title":           e["epic"]["title"],
            "status":          e["epic"]["status"],
            "total_children":  total,
            "closed_children": closed,
            "progress_pct":    pct,
        })
    }).collect();
    Ok(serde_json::Value::Array(result))
}

// ── Stale issues ──────────────────────────────────────────────────────────────

use ramiel::models::{StaleSeverity, StaleTask, TriageAction, TriageSuggestion};

/// List stale issues enriched with severity classification.
pub async fn list_stale_enriched(dir: &str, days: u64) -> Result<Vec<StaleTask>> {
    let tasks = list_tasks(dir, None, None).await?;
    let now = chrono::Utc::now();
    let cutoff = now - chrono::Duration::days(days as i64);

    let stale: Vec<StaleTask> = tasks
        .into_iter()
        .filter(|t| matches!(t.status.as_str(), "open" | "in_progress" | "blocked"))
        .filter_map(|t| {
            let ts = t.updated_at.as_deref().or(t.created_at.as_deref())?;
            let dt = chrono::DateTime::parse_from_rfc3339(ts).ok()?;
            if dt >= cutoff {
                return None;
            }
            let staleness_days = (now - dt.with_timezone(&chrono::Utc)).num_days().max(0) as u32;
            let severity = StaleSeverity::from_days(staleness_days);
            Some(StaleTask {
                id: t.id,
                title: t.title,
                status: t.status,
                priority: t.priority,
                issue_type: t.issue_type,
                owner: t.owner,
                staleness_days,
                last_activity_date: ts.to_string(),
                severity,
            })
        })
        .collect();
    Ok(stale)
}

/// Generate triage suggestions for stale/neglected tasks.
pub async fn get_triage_suggestions(dir: &str) -> Result<Vec<TriageSuggestion>> {
    let stale = list_stale_enriched(dir, 7).await?;
    let mut suggestions = Vec::new();

    for task in &stale {
        let action_and_reason = match task.status.as_str() {
            "blocked" if task.severity == StaleSeverity::Abandoned => Some((
                TriageAction::Close,
                "Blocked for 30+ days with no progress".to_string(),
            )),
            "blocked" if task.severity == StaleSeverity::Stale => Some((
                TriageAction::Close,
                "Blocked for 14+ days — consider closing or removing blocker".to_string(),
            )),
            "open" if task.priority.unwrap_or(0) >= 3 && task.staleness_days >= 14 => Some((
                TriageAction::Defer,
                format!(
                    "Low priority (P{}) and untouched for {} days",
                    task.priority.unwrap_or(0),
                    task.staleness_days
                ),
            )),
            "in_progress" if task.staleness_days >= 14 => Some((
                TriageAction::Reassign,
                format!(
                    "In progress with no updates for {} days",
                    task.staleness_days
                ),
            )),
            "open" if task.staleness_days >= 30 => Some((
                TriageAction::Close,
                format!(
                    "Open and untouched for {} days — may no longer be relevant",
                    task.staleness_days
                ),
            )),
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

    suggestions.sort_by(|a, b| b.staleness_days.cmp(&a.staleness_days));
    Ok(suggestions)
}

// ── Critical Path Engine ─────────────────────────────────────────────────────

use ramiel::critical_path::{self, DepGraph, TaskNode};

/// Build a DepGraph from all tasks + DOT blocking edges.
async fn build_dep_graph(dir: &str) -> Result<DepGraph> {
    let tasks = list_tasks(dir, None, None).await?;
    let dot = graph_dot(dir, None).await.unwrap_or_default();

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

/// Ready tasks ranked by impact score descending.
pub async fn list_ready_ranked(dir: &str) -> Result<serde_json::Value> {
    let graph = build_dep_graph(dir).await?;
    let scores = critical_path::compute_impact_scores(&graph);
    let (_, cp_set) = critical_path::compute_critical_path(&graph);
    let ready = list_ready(dir).await?;

    let mut ranked: Vec<serde_json::Value> = ready
        .into_iter()
        .map(|t| {
            let score = scores.get(&t.id).map(|s| s.score).unwrap_or(0.0);
            let on_cp = cp_set.contains(&t.id);
            serde_json::json!({
                "id": t.id,
                "title": t.title,
                "status": t.status,
                "priority": t.priority,
                "impact_score": score,
                "on_critical_path": on_cp,
            })
        })
        .collect();

    ranked.sort_by(|a, b| {
        let sa = a["impact_score"].as_f64().unwrap_or(0.0);
        let sb = b["impact_score"].as_f64().unwrap_or(0.0);
        sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
    });

    Ok(serde_json::Value::Array(ranked))
}

/// Top bottleneck tasks ranked by impact score.
pub async fn get_bottlenecks(dir: &str) -> Result<serde_json::Value> {
    let graph = build_dep_graph(dir).await?;
    let scores = critical_path::compute_impact_scores(&graph);
    let bottlenecks = critical_path::compute_bottlenecks(&graph, &scores, 10);
    Ok(serde_json::to_value(bottlenecks).unwrap_or_default())
}

/// The critical path chain (ordered task IDs).
pub async fn get_critical_path(dir: &str) -> Result<serde_json::Value> {
    let graph = build_dep_graph(dir).await?;
    let (path, _) = critical_path::compute_critical_path(&graph);

    // Enrich with task details
    let enriched: Vec<serde_json::Value> = path
        .iter()
        .filter_map(|id| {
            graph.nodes.get(id).map(|n| {
                serde_json::json!({
                    "id": n.id,
                    "title": n.title,
                    "status": n.status,
                    "priority": n.priority,
                })
            })
        })
        .collect();

    Ok(serde_json::Value::Array(enriched))
}

// ── Velocity Analytics ───────────────────────────────────────────────────────

/// Return the ISO week start (Monday) for a given date.
fn week_start(date: NaiveDate) -> NaiveDate {
    date - chrono::Duration::days(date.weekday().num_days_from_monday() as i64)
}

/// Parse an RFC 3339 timestamp string into a NaiveDate.
fn parse_date(s: &str) -> Option<NaiveDate> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.with_timezone(&Utc).date_naive())
}

/// A single week's velocity snapshot.
#[derive(Debug, Clone, serde::Serialize)]
pub struct WeeklySnapshot {
    pub week_start: String, // ISO date of Monday
    pub created: u64,
    pub closed: u64,
    pub net_change: i64,    // created - closed
    pub open_total: u64,    // cumulative open at end of week
    pub in_progress_total: u64,
    pub closed_total: u64,
    pub avg_lead_time_hours: f64,
    pub p90_lead_time_hours: f64,
}

/// Aggregate velocity metrics.
#[derive(Debug, Clone, serde::Serialize)]
pub struct VelocityMetrics {
    pub throughput_last_week: u64,
    pub throughput_4w_avg: f64,
    pub backlog_trend: i64,       // net change last 4 weeks
    pub backlog_trend_direction: String, // "growing", "shrinking", "stable"
    pub avg_lead_time_hours: f64,
    pub p90_lead_time_hours: f64,
    pub total_open: u64,
    pub total_closed: u64,
    pub total_in_progress: u64,
}

/// GET /api/velocity — compute velocity metrics from all tasks.
pub async fn get_velocity_metrics(dir: &str) -> Result<VelocityMetrics> {
    let tasks = list_tasks(dir, None, None).await?;
    let now = Utc::now().date_naive();
    let this_week = week_start(now);

    // Compute lead times for closed tasks
    let mut lead_times: Vec<f64> = Vec::new();
    let mut closed_per_week: std::collections::HashMap<NaiveDate, u64> = std::collections::HashMap::new();
    let mut created_per_week: std::collections::HashMap<NaiveDate, u64> = std::collections::HashMap::new();

    let mut total_open = 0u64;
    let mut total_closed = 0u64;
    let mut total_in_progress = 0u64;

    for task in &tasks {
        match task.status.as_str() {
            "open" | "blocked" | "deferred" => total_open += 1,
            "in_progress" => total_in_progress += 1,
            "closed" => total_closed += 1,
            _ => total_open += 1,
        }

        // Bucket created_at by week
        if let Some(created) = task.created_at.as_deref().and_then(parse_date) {
            let w = week_start(created);
            *created_per_week.entry(w).or_insert(0) += 1;
        }

        // For closed tasks: bucket by closed week and compute lead time
        if task.status == "closed" {
            if let Some(closed) = task.closed_at.as_deref().and_then(parse_date) {
                let w = week_start(closed);
                *closed_per_week.entry(w).or_insert(0) += 1;

                // Lead time = closed_at - created_at
                if let Some(created) = task.created_at.as_deref().and_then(parse_date) {
                    let hours = (closed - created).num_hours().max(0) as f64;
                    lead_times.push(hours);
                }
            }
        }
    }

    // Throughput: last week and 4-week rolling average
    let last_week = this_week - chrono::Duration::weeks(1);
    let throughput_last_week = closed_per_week.get(&last_week).copied().unwrap_or(0);

    let mut throughput_4w: u64 = 0;
    for i in 1..=4 {
        let w = this_week - chrono::Duration::weeks(i);
        throughput_4w += closed_per_week.get(&w).copied().unwrap_or(0);
    }
    let throughput_4w_avg = throughput_4w as f64 / 4.0;

    // Backlog trend: net change over last 4 weeks
    let mut backlog_trend: i64 = 0;
    for i in 1..=4 {
        let w = this_week - chrono::Duration::weeks(i);
        let created = created_per_week.get(&w).copied().unwrap_or(0) as i64;
        let closed = closed_per_week.get(&w).copied().unwrap_or(0) as i64;
        backlog_trend += created - closed;
    }
    let backlog_trend_direction = if backlog_trend > 0 {
        "growing".to_string()
    } else if backlog_trend < 0 {
        "shrinking".to_string()
    } else {
        "stable".to_string()
    };

    // Lead time stats
    lead_times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let avg_lead_time_hours = if lead_times.is_empty() {
        0.0
    } else {
        lead_times.iter().sum::<f64>() / lead_times.len() as f64
    };
    let p90_lead_time_hours = if lead_times.is_empty() {
        0.0
    } else {
        let idx = ((lead_times.len() as f64 * 0.9).ceil() as usize).min(lead_times.len()) - 1;
        lead_times[idx]
    };

    Ok(VelocityMetrics {
        throughput_last_week,
        throughput_4w_avg,
        backlog_trend,
        backlog_trend_direction,
        avg_lead_time_hours,
        p90_lead_time_hours,
        total_open,
        total_closed,
        total_in_progress,
    })
}

/// GET /api/velocity/history?weeks=8 — weekly snapshots for charting.
pub async fn get_velocity_history(dir: &str, weeks: u32) -> Result<Vec<WeeklySnapshot>> {
    let tasks = list_tasks(dir, None, None).await?;
    let now = Utc::now().date_naive();
    let this_week = week_start(now);
    let weeks = weeks.max(1).min(52); // clamp to reasonable range

    // Bucket tasks by created and closed week, and collect lead times per week
    let mut created_per_week: std::collections::HashMap<NaiveDate, u64> = std::collections::HashMap::new();
    let mut closed_per_week: std::collections::HashMap<NaiveDate, u64> = std::collections::HashMap::new();
    let mut lead_times_per_week: std::collections::HashMap<NaiveDate, Vec<f64>> = std::collections::HashMap::new();

    for task in &tasks {
        if let Some(created) = task.created_at.as_deref().and_then(parse_date) {
            let w = week_start(created);
            *created_per_week.entry(w).or_insert(0) += 1;
        }
        if task.status == "closed" {
            if let Some(closed) = task.closed_at.as_deref().and_then(parse_date) {
                let w = week_start(closed);
                *closed_per_week.entry(w).or_insert(0) += 1;

                if let Some(created) = task.created_at.as_deref().and_then(parse_date) {
                    let hours = (closed - created).num_hours().max(0) as f64;
                    lead_times_per_week.entry(w).or_default().push(hours);
                }
            }
        }
    }

    // Build weekly snapshots going back `weeks` weeks
    // We need cumulative totals, so first collect all weeks and sort
    let mut all_weeks: std::collections::BTreeSet<NaiveDate> = std::collections::BTreeSet::new();
    all_weeks.extend(created_per_week.keys());
    all_weeks.extend(closed_per_week.keys());
    // Ensure we have entries for the requested range
    for i in 0..weeks {
        all_weeks.insert(this_week - chrono::Duration::weeks(i as i64));
    }

    // Compute cumulative totals across all weeks
    let mut cumulative_created: u64 = 0;
    let mut cumulative_closed: u64 = 0;
    let mut snapshots_map: std::collections::BTreeMap<NaiveDate, (u64, u64, u64, u64)> = std::collections::BTreeMap::new();

    for w in &all_weeks {
        let created = created_per_week.get(w).copied().unwrap_or(0);
        let closed = closed_per_week.get(w).copied().unwrap_or(0);
        cumulative_created += created;
        cumulative_closed += closed;
        let open_total = cumulative_created.saturating_sub(cumulative_closed);
        snapshots_map.insert(*w, (created, closed, open_total, cumulative_closed));
    }

    // Return only the last `weeks` snapshots
    let cutoff = this_week - chrono::Duration::weeks(weeks as i64);
    let snapshots: Vec<WeeklySnapshot> = snapshots_map
        .iter()
        .filter(|(w, _)| **w > cutoff)
        .map(|(w, (created, closed, open_total, closed_total))| {
            let mut lts = lead_times_per_week.get(w).cloned().unwrap_or_default();
            lts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let avg = if lts.is_empty() { 0.0 } else { lts.iter().sum::<f64>() / lts.len() as f64 };
            let p90 = if lts.is_empty() { 0.0 } else {
                let idx = ((lts.len() as f64 * 0.9).ceil() as usize).min(lts.len()) - 1;
                lts[idx]
            };
            WeeklySnapshot {
                week_start: w.format("%Y-%m-%d").to_string(),
                created: *created,
                closed: *closed,
                net_change: *created as i64 - *closed as i64,
                open_total: *open_total,
                in_progress_total: 0, // approximation — we don't have per-week in_progress snapshots
                closed_total: *closed_total,
                avg_lead_time_hours: avg,
                p90_lead_time_hours: p90,
            }
        })
        .collect();

    Ok(snapshots)
}

/// Epic burndown entry: a time-series point for an epic's progress.
#[derive(Debug, Clone, serde::Serialize)]
pub struct EpicBurndownEntry {
    pub epic_id: String,
    pub epic_title: String,
    pub total_children: u64,
    pub closed_children: u64,
    pub progress_pct: f64,
    pub open_children: u64,
}

/// GET /api/epics/burndown — current burndown state per epic.
pub async fn get_epics_burndown(dir: &str) -> Result<Vec<EpicBurndownEntry>> {
    let raw = run_bd(dir, &["epic", "status", "--json"])
        .await
        .context("bd epic status failed")?;
    let arr: Vec<serde_json::Value> = serde_json::from_str(&raw)
        .context("failed to parse bd epic status output")?;

    let entries: Vec<EpicBurndownEntry> = arr
        .into_iter()
        .map(|e| {
            let total = e["total_children"].as_u64().unwrap_or(0);
            let closed = e["closed_children"].as_u64().unwrap_or(0);
            let pct = if total > 0 { closed as f64 / total as f64 * 100.0 } else { 0.0 };
            EpicBurndownEntry {
                epic_id: e["epic"]["id"].as_str().unwrap_or("").to_string(),
                epic_title: e["epic"]["title"].as_str().unwrap_or("").to_string(),
                total_children: total,
                closed_children: closed,
                progress_pct: pct,
                open_children: total.saturating_sub(closed),
            }
        })
        .collect();

    Ok(entries)
}
