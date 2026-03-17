use std::collections::{HashMap, HashSet, VecDeque};

use crate::models::TaskDetail;

// ── Types ─────────────────────────────────────────────────────────────────────

/// Minimal task info needed for impact score computation.
pub struct TaskNode {
    pub priority: Option<i64>,
    pub status: String,
}

// ── Priority weight ───────────────────────────────────────────────────────────

/// Map numeric priority to impact weight.
/// P0 = 16, P1 = 8, P2 = 4, P3 = 2, P4 = 1.
/// Missing priority defaults to P2 weight (4).
pub fn priority_weight(priority: Option<i64>) -> f64 {
    match priority.unwrap_or(2) {
        0 => 16.0,
        1 => 8.0,
        2 => 4.0,
        3 => 2.0,
        4 => 1.0,
        _ => 4.0,
    }
}

// ── Graph builder ─────────────────────────────────────────────────────────────

/// Build the inputs for [`compute_impact_scores`] from a slice of enriched task details.
///
/// Each `TaskDetail` contains a `dependencies` list where entries with
/// `dependency_type == "blocks"` mean "dep.id blocks this task."
/// We reverse that to build `blocks_graph[dep.id] → [this task's id]`.
pub fn build_graph(
    details: &[TaskDetail],
) -> (HashMap<String, TaskNode>, HashMap<String, Vec<String>>) {
    let mut tasks: HashMap<String, TaskNode> = HashMap::new();
    let mut blocks_graph: HashMap<String, Vec<String>> = HashMap::new();

    for detail in details {
        tasks.insert(
            detail.id.clone(),
            TaskNode {
                priority: detail.priority,
                status: detail.status.clone(),
            },
        );

        if let Some(ref deps) = detail.dependencies {
            for dep in deps {
                if dep.dependency_type == "blocks" {
                    blocks_graph
                        .entry(dep.id.clone())
                        .or_default()
                        .push(detail.id.clone());
                }
            }
        }
    }

    (tasks, blocks_graph)
}

// ── Core algorithm ────────────────────────────────────────────────────────────

/// Compute impact scores for all tasks via weighted fan-out traversal.
///
/// For each non-closed task, performs BFS down the `blocks_graph` counting
/// blocked descendants weighted by their priority. Tasks with no downstream
/// dependencies score 0.
///
/// - `tasks`: map of task_id → TaskNode (priority + status)
/// - `blocks_graph`: adjacency list where key blocks each value
///   (i.e., `blocks_graph["A"] = ["B", "C"]` means A blocks B and C)
pub fn compute_impact_scores(
    tasks: &HashMap<String, TaskNode>,
    blocks_graph: &HashMap<String, Vec<String>>,
) -> HashMap<String, f64> {
    let mut scores: HashMap<String, f64> = HashMap::new();

    for (task_id, info) in tasks {
        if info.status == "closed" {
            scores.insert(task_id.clone(), 0.0);
            continue;
        }

        let score = bfs_fan_out(task_id, tasks, blocks_graph);
        scores.insert(task_id.clone(), score);
    }

    scores
}

/// BFS from `start`, summing priority weights of all reachable non-closed descendants.
fn bfs_fan_out(
    start: &str,
    tasks: &HashMap<String, TaskNode>,
    blocks_graph: &HashMap<String, Vec<String>>,
) -> f64 {
    let mut score = 0.0;
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();

    visited.insert(start.to_string());

    if let Some(dependents) = blocks_graph.get(start) {
        for dep in dependents {
            if visited.insert(dep.clone()) {
                queue.push_back(dep.clone());
            }
        }
    }

    while let Some(current) = queue.pop_front() {
        if let Some(info) = tasks.get(current.as_str()) {
            if info.status != "closed" {
                score += priority_weight(info.priority);
            }
        }

        if let Some(dependents) = blocks_graph.get(current.as_str()) {
            for dep in dependents {
                if visited.insert(dep.clone()) {
                    queue.push_back(dep.clone());
                }
            }
        }
    }

    score
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn node(priority: Option<i64>, status: &str) -> TaskNode {
        TaskNode {
            priority,
            status: status.to_string(),
        }
    }

    #[test]
    fn test_priority_weights() {
        assert_eq!(priority_weight(Some(0)), 16.0);
        assert_eq!(priority_weight(Some(1)), 8.0);
        assert_eq!(priority_weight(Some(2)), 4.0);
        assert_eq!(priority_weight(Some(3)), 2.0);
        assert_eq!(priority_weight(Some(4)), 1.0);
        assert_eq!(priority_weight(None), 4.0); // defaults to P2
    }

    #[test]
    fn test_leaf_task_scores_zero() {
        let mut tasks = HashMap::new();
        tasks.insert("leaf".to_string(), node(Some(0), "open"));

        let blocks_graph = HashMap::new(); // no edges

        let scores = compute_impact_scores(&tasks, &blocks_graph);
        assert_eq!(scores["leaf"], 0.0);
    }

    #[test]
    fn test_single_dependency() {
        // A blocks B
        let mut tasks = HashMap::new();
        tasks.insert("A".to_string(), node(Some(1), "open"));
        tasks.insert("B".to_string(), node(Some(2), "open"));

        let mut blocks_graph = HashMap::new();
        blocks_graph.insert("A".to_string(), vec!["B".to_string()]);

        let scores = compute_impact_scores(&tasks, &blocks_graph);
        assert_eq!(scores["A"], 4.0); // B is P2 = 4
        assert_eq!(scores["B"], 0.0); // B has no dependents
    }

    #[test]
    fn test_chain_dependency() {
        // A blocks B blocks C
        let mut tasks = HashMap::new();
        tasks.insert("A".to_string(), node(Some(1), "open"));
        tasks.insert("B".to_string(), node(Some(0), "open"));
        tasks.insert("C".to_string(), node(Some(4), "open"));

        let mut blocks_graph = HashMap::new();
        blocks_graph.insert("A".to_string(), vec!["B".to_string()]);
        blocks_graph.insert("B".to_string(), vec!["C".to_string()]);

        let scores = compute_impact_scores(&tasks, &blocks_graph);
        assert_eq!(scores["A"], 16.0 + 1.0); // B(P0=16) + C(P4=1) = 17
        assert_eq!(scores["B"], 1.0); // C(P4=1)
        assert_eq!(scores["C"], 0.0);
    }

    #[test]
    fn test_fan_out() {
        // A blocks B, C, D
        let mut tasks = HashMap::new();
        tasks.insert("A".to_string(), node(Some(2), "open"));
        tasks.insert("B".to_string(), node(Some(0), "open"));
        tasks.insert("C".to_string(), node(Some(1), "open"));
        tasks.insert("D".to_string(), node(Some(3), "open"));

        let mut blocks_graph = HashMap::new();
        blocks_graph.insert(
            "A".to_string(),
            vec!["B".to_string(), "C".to_string(), "D".to_string()],
        );

        let scores = compute_impact_scores(&tasks, &blocks_graph);
        assert_eq!(scores["A"], 16.0 + 8.0 + 2.0); // B(P0) + C(P1) + D(P3) = 26
    }

    #[test]
    fn test_diamond_dependency() {
        // A blocks B and C; both B and C block D
        // D should only be counted once for A
        let mut tasks = HashMap::new();
        tasks.insert("A".to_string(), node(Some(2), "open"));
        tasks.insert("B".to_string(), node(Some(1), "open"));
        tasks.insert("C".to_string(), node(Some(1), "open"));
        tasks.insert("D".to_string(), node(Some(0), "open"));

        let mut blocks_graph = HashMap::new();
        blocks_graph.insert("A".to_string(), vec!["B".to_string(), "C".to_string()]);
        blocks_graph.insert("B".to_string(), vec!["D".to_string()]);
        blocks_graph.insert("C".to_string(), vec!["D".to_string()]);

        let scores = compute_impact_scores(&tasks, &blocks_graph);
        // A → B(P1=8) + C(P1=8) + D(P0=16, counted once) = 32
        assert_eq!(scores["A"], 32.0);
    }

    #[test]
    fn test_closed_descendants_not_counted() {
        // A blocks B (closed) blocks C (open)
        let mut tasks = HashMap::new();
        tasks.insert("A".to_string(), node(Some(2), "open"));
        tasks.insert("B".to_string(), node(Some(0), "closed"));
        tasks.insert("C".to_string(), node(Some(1), "open"));

        let mut blocks_graph = HashMap::new();
        blocks_graph.insert("A".to_string(), vec!["B".to_string()]);
        blocks_graph.insert("B".to_string(), vec!["C".to_string()]);

        let scores = compute_impact_scores(&tasks, &blocks_graph);
        // B is closed (weight=0), C is P1=8, but B is still traversed
        assert_eq!(scores["A"], 8.0); // only C counted
    }

    #[test]
    fn test_closed_task_scores_zero() {
        let mut tasks = HashMap::new();
        tasks.insert("A".to_string(), node(Some(0), "closed"));
        tasks.insert("B".to_string(), node(Some(2), "open"));

        let mut blocks_graph = HashMap::new();
        blocks_graph.insert("A".to_string(), vec!["B".to_string()]);

        let scores = compute_impact_scores(&tasks, &blocks_graph);
        assert_eq!(scores["A"], 0.0); // closed tasks always score 0
    }

    #[test]
    fn test_cycle_handling() {
        // A blocks B blocks A (cycle) — BFS visited set prevents infinite loop
        let mut tasks = HashMap::new();
        tasks.insert("A".to_string(), node(Some(1), "open"));
        tasks.insert("B".to_string(), node(Some(2), "open"));

        let mut blocks_graph = HashMap::new();
        blocks_graph.insert("A".to_string(), vec!["B".to_string()]);
        blocks_graph.insert("B".to_string(), vec!["A".to_string()]);

        let scores = compute_impact_scores(&tasks, &blocks_graph);
        // A sees B(P2=4), B sees A(P1=8) — no infinite loop
        assert_eq!(scores["A"], 4.0);
        assert_eq!(scores["B"], 8.0);
    }

    #[test]
    fn test_build_graph_from_task_details() {
        use crate::models::{DepTask, TaskDetail};

        let details = vec![
            TaskDetail {
                id: "task-1".to_string(),
                title: "Task 1".to_string(),
                status: "open".to_string(),
                priority: Some(0),
                issue_type: None,
                owner: None,
                parent: None,
                labels: None,
                description: None,
                design: None,
                notes: None,
                acceptance_criteria: None,
                dependencies: Some(vec![DepTask {
                    id: "task-2".to_string(),
                    title: Some("Task 2".to_string()),
                    status: Some("open".to_string()),
                    priority: Some(1),
                    dependency_type: "blocks".to_string(),
                }]),
            },
            TaskDetail {
                id: "task-2".to_string(),
                title: "Task 2".to_string(),
                status: "open".to_string(),
                priority: Some(1),
                issue_type: None,
                owner: None,
                parent: None,
                labels: None,
                description: None,
                design: None,
                notes: None,
                acceptance_criteria: None,
                dependencies: None,
            },
        ];

        let (tasks, blocks_graph) = build_graph(&details);

        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks["task-1"].priority, Some(0));
        assert_eq!(tasks["task-2"].status, "open");

        // task-2 blocks task-1
        assert_eq!(blocks_graph["task-2"], vec!["task-1".to_string()]);
        assert!(!blocks_graph.contains_key("task-1"));

        let scores = compute_impact_scores(&tasks, &blocks_graph);
        assert_eq!(scores["task-2"], 16.0); // task-1 is P0=16
        assert_eq!(scores["task-1"], 0.0); // no dependents
    }

    #[test]
    fn test_empty_graph() {
        let tasks: HashMap<String, TaskNode> = HashMap::new();
        let blocks_graph: HashMap<String, Vec<String>> = HashMap::new();

        let scores = compute_impact_scores(&tasks, &blocks_graph);
        assert!(scores.is_empty());
    }

    #[test]
    fn test_parent_child_deps_not_counted_as_blocks() {
        use crate::models::{DepTask, TaskDetail};

        let details = vec![
            TaskDetail {
                id: "child".to_string(),
                title: "Child".to_string(),
                status: "open".to_string(),
                priority: Some(1),
                issue_type: None,
                owner: None,
                parent: Some("parent".to_string()),
                labels: None,
                description: None,
                design: None,
                notes: None,
                acceptance_criteria: None,
                dependencies: Some(vec![DepTask {
                    id: "parent".to_string(),
                    title: Some("Parent".to_string()),
                    status: Some("open".to_string()),
                    priority: Some(0),
                    dependency_type: "parent-child".to_string(),
                }]),
            },
            TaskDetail {
                id: "parent".to_string(),
                title: "Parent".to_string(),
                status: "open".to_string(),
                priority: Some(0),
                issue_type: Some("epic".to_string()),
                owner: None,
                parent: None,
                labels: None,
                description: None,
                design: None,
                notes: None,
                acceptance_criteria: None,
                dependencies: None,
            },
        ];

        let (tasks, blocks_graph) = build_graph(&details);

        // parent-child deps should NOT create blocks edges
        assert!(blocks_graph.is_empty());

        let scores = compute_impact_scores(&tasks, &blocks_graph);
        assert_eq!(scores["parent"], 0.0);
        assert_eq!(scores["child"], 0.0);
    }
}
