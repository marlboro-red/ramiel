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

/// Graph node for JSON API response
#[derive(Debug, Clone, serde::Serialize)]
pub struct GraphNode {
    pub id: String,
    pub title: String,
    pub status: String,
    pub priority: Option<i64>,
    #[serde(rename = "type")]
    pub issue_type: Option<String>,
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

/// Proxy bd graph --all --html (or bd graph <id> --html)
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

/// Proxy bd graph --all --dot (or bd graph <id> --dot)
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
