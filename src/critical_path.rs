// Critical path prioritization engine.
//
// Pure graph algorithms for dependency-aware task prioritization:
// - Impact score: weighted fan-out traversal measuring downstream work unblocked
// - Critical path: topological longest-path identifying the minimum-time sequence
// - Bottleneck detection: tasks whose completion unblocks the most work

use std::collections::{HashMap, HashSet, VecDeque};

use serde::Serialize;

// ── Priority weighting ───────────────────────────────────────────────────────

/// Priority-based weight: P0=16, P1=8, P2=4, P3=2, P4=1
fn priority_weight(priority: Option<i64>) -> f64 {
    match priority.unwrap_or(3) {
        0 => 16.0,
        1 => 8.0,
        2 => 4.0,
        3 => 2.0,
        _ => 1.0,
    }
}

// ── Graph data structures ────────────────────────────────────────────────────

/// Minimal task info for graph computations.
#[derive(Debug, Clone)]
pub struct TaskNode {
    pub id: String,
    pub title: String,
    pub status: String,
    pub priority: Option<i64>,
}

/// In-memory dependency graph built from task data.
/// Edges represent "blocks" relationships only (not parent-child containment).
#[derive(Debug, Default)]
pub struct DepGraph {
    pub nodes: HashMap<String, TaskNode>,
    /// blocker_id → set of task IDs that it blocks (downstream)
    pub dependents: HashMap<String, HashSet<String>>,
    /// blocked_id → set of task IDs that block it (upstream)
    pub blockers: HashMap<String, HashSet<String>>,
}

impl DepGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_node(&mut self, node: TaskNode) {
        let id = node.id.clone();
        self.dependents.entry(id.clone()).or_default();
        self.blockers.entry(id.clone()).or_default();
        self.nodes.insert(id, node);
    }

    /// Add a blocking edge: `blocker` must complete before `blocked` can proceed.
    pub fn add_blocking_edge(&mut self, blocker: &str, blocked: &str) {
        self.dependents
            .entry(blocker.to_string())
            .or_default()
            .insert(blocked.to_string());
        self.blockers
            .entry(blocked.to_string())
            .or_default()
            .insert(blocker.to_string());
    }

    fn is_active(node: &TaskNode) -> bool {
        node.status != "closed" && node.status != "deferred"
    }
}

// ── Impact scores ────────────────────────────────────────────────────────────

/// Impact score result for a single task.
#[derive(Debug, Clone, Serialize)]
pub struct ImpactScore {
    pub task_id: String,
    pub score: f64,
    pub downstream_count: usize,
}

/// Compute impact scores for all active (non-closed, non-deferred) tasks.
///
/// Score = sum of priority_weight(descendant) for all reachable active descendants
/// in the blocking dependency graph. Tasks with no downstream work score 0.
pub fn compute_impact_scores(graph: &DepGraph) -> HashMap<String, ImpactScore> {
    let mut scores = HashMap::new();

    for (id, node) in &graph.nodes {
        if !DepGraph::is_active(node) {
            continue;
        }

        // BFS down the blocking graph counting active descendants
        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();
        let mut total_score = 0.0;
        let mut downstream_count = 0usize;

        if let Some(deps) = graph.dependents.get(id) {
            for dep_id in deps {
                if visited.insert(dep_id.clone()) {
                    queue.push_back(dep_id.clone());
                }
            }
        }

        while let Some(current) = queue.pop_front() {
            if let Some(n) = graph.nodes.get(&current) {
                if DepGraph::is_active(n) {
                    total_score += priority_weight(n.priority);
                    downstream_count += 1;
                }
            }
            if let Some(next_deps) = graph.dependents.get(&current) {
                for next_id in next_deps {
                    if visited.insert(next_id.clone()) {
                        queue.push_back(next_id.clone());
                    }
                }
            }
        }

        scores.insert(
            id.clone(),
            ImpactScore {
                task_id: id.clone(),
                score: total_score,
                downstream_count,
            },
        );
    }

    scores
}

// ── Critical path ────────────────────────────────────────────────────────────

/// Compute the critical path: the longest weighted path through the active task DAG.
///
/// Uses topological sort (Kahn's algorithm) + longest-path dynamic programming.
/// Weight per node = priority_weight(node.priority).
///
/// Returns (ordered path as Vec<TaskId>, set of all task IDs on the path).
/// Gracefully handles cycles by excluding tasks involved in cycles.
pub fn compute_critical_path(graph: &DepGraph) -> (Vec<String>, HashSet<String>) {
    let open_ids: HashSet<&String> = graph
        .nodes
        .iter()
        .filter(|(_, n)| DepGraph::is_active(n))
        .map(|(id, _)| id)
        .collect();

    if open_ids.is_empty() {
        return (Vec::new(), HashSet::new());
    }

    // Kahn's algorithm: compute in-degree for each active task
    let mut in_degree: HashMap<&String, usize> = HashMap::new();
    for id in &open_ids {
        in_degree.insert(id, 0);
    }
    for id in &open_ids {
        if let Some(deps) = graph.dependents.get(*id) {
            for dep_id in deps {
                if open_ids.contains(dep_id) {
                    *in_degree.entry(dep_id).or_insert(0) += 1;
                }
            }
        }
    }

    // Topological sort
    let mut queue: VecDeque<&String> = in_degree
        .iter()
        .filter(|(_, &deg)| deg == 0)
        .map(|(&id, _)| id)
        .collect();

    let mut topo_order: Vec<&String> = Vec::new();

    while let Some(id) = queue.pop_front() {
        topo_order.push(id);
        if let Some(deps) = graph.dependents.get(id) {
            for dep_id in deps {
                if let Some(deg) = in_degree.get_mut(dep_id) {
                    *deg -= 1;
                    if *deg == 0 {
                        queue.push_back(dep_id);
                    }
                }
            }
        }
    }
    // Tasks with non-zero in_degree after Kahn's are in cycles — excluded.

    // Longest path DP: for each node in topo order, relax edges
    let mut dist: HashMap<&String, f64> = HashMap::new();
    let mut predecessor: HashMap<&String, &String> = HashMap::new();

    for &id in &topo_order {
        let node_weight = priority_weight(graph.nodes.get(id).and_then(|n| n.priority));
        let current_dist = *dist.get(id).unwrap_or(&0.0) + node_weight;

        if let Some(deps) = graph.dependents.get(id) {
            for dep_id in deps {
                if open_ids.contains(dep_id) {
                    let existing = *dist.get(dep_id).unwrap_or(&0.0);
                    if current_dist > existing {
                        dist.insert(dep_id, current_dist);
                        predecessor.insert(dep_id, id);
                    }
                }
            }
        }
    }

    // Trace back from the node with maximum distance
    let end = dist
        .iter()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal));

    let mut path = Vec::new();
    let mut path_set = HashSet::new();

    if let Some((&end_id, _)) = end {
        let mut current = end_id;
        path.push(current.clone());
        path_set.insert(current.clone());
        while let Some(&prev) = predecessor.get(current) {
            path.push(prev.clone());
            path_set.insert(prev.clone());
            current = prev;
        }
        path.reverse();
    }

    (path, path_set)
}

// ── Bottleneck detection ─────────────────────────────────────────────────────

/// A bottleneck task: single task whose completion unblocks the most downstream work.
#[derive(Debug, Clone, Serialize)]
pub struct Bottleneck {
    pub task_id: String,
    pub title: String,
    pub impact_score: f64,
    pub fan_out: usize,
    pub directly_unblocked: Vec<String>,
}

/// Identify top bottleneck tasks ranked by impact score.
///
/// Bottlenecks are tasks with non-zero impact scores, sorted descending.
/// Each includes its direct fan-out count and the IDs of directly unblocked tasks.
pub fn compute_bottlenecks(
    graph: &DepGraph,
    impact_scores: &HashMap<String, ImpactScore>,
    limit: usize,
) -> Vec<Bottleneck> {
    let mut bottlenecks: Vec<Bottleneck> = impact_scores
        .iter()
        .filter(|(_, s)| s.score > 0.0)
        .map(|(id, s)| {
            let directly_unblocked: Vec<String> = graph
                .dependents
                .get(id)
                .map(|deps| {
                    deps.iter()
                        .filter(|d| {
                            graph
                                .nodes
                                .get(*d)
                                .map_or(false, |n| DepGraph::is_active(n))
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();

            Bottleneck {
                task_id: id.clone(),
                title: graph
                    .nodes
                    .get(id)
                    .map(|n| n.title.clone())
                    .unwrap_or_default(),
                impact_score: s.score,
                fan_out: directly_unblocked.len(),
                directly_unblocked,
            }
        })
        .collect();

    bottlenecks.sort_by(|a, b| {
        b.impact_score
            .partial_cmp(&a.impact_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    bottlenecks.truncate(limit);
    bottlenecks
}

// ── Graph builder from DOT ───────────────────────────────────────────────────

/// Parse "blocks" edges from a Graphviz DOT string.
/// Returns Vec<(blocker_id, blocked_id)>.
pub fn parse_blocking_edges_from_dot(dot: &str) -> Vec<(String, String)> {
    let mut edges = Vec::new();

    for line in dot.lines() {
        let line = line.trim();
        let Some(arrow_pos) = line.find("->") else {
            continue;
        };

        // Only extract "blocks" edges
        if !line.contains("label=\"blocks\"") {
            continue;
        }

        let left = line[..arrow_pos].trim().trim_matches('"');
        let right = &line[arrow_pos + 2..];
        let target_end = right.find('[').unwrap_or(right.len());
        let target = right[..target_end]
            .trim()
            .trim_matches('"')
            .trim_matches(';');

        if !left.is_empty() && !target.is_empty() {
            edges.push((left.to_string(), target.to_string()));
        }
    }

    edges
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_graph() -> DepGraph {
        let mut g = DepGraph::new();
        // A blocks B, B blocks C — chain of 3
        g.add_node(TaskNode {
            id: "a".into(),
            title: "Task A".into(),
            status: "open".into(),
            priority: Some(0),
        });
        g.add_node(TaskNode {
            id: "b".into(),
            title: "Task B".into(),
            status: "open".into(),
            priority: Some(1),
        });
        g.add_node(TaskNode {
            id: "c".into(),
            title: "Task C".into(),
            status: "open".into(),
            priority: Some(2),
        });
        g.add_node(TaskNode {
            id: "d".into(),
            title: "Task D".into(),
            status: "open".into(),
            priority: Some(3),
        });
        g.add_blocking_edge("a", "b");
        g.add_blocking_edge("b", "c");
        // D is independent
        g
    }

    #[test]
    fn test_impact_scores() {
        let g = make_graph();
        let scores = compute_impact_scores(&g);
        // A blocks B which blocks C: score = weight(B) + weight(C) = 8 + 4 = 12
        assert_eq!(scores["a"].score, 12.0);
        assert_eq!(scores["a"].downstream_count, 2);
        // B blocks C: score = weight(C) = 4
        assert_eq!(scores["b"].score, 4.0);
        assert_eq!(scores["b"].downstream_count, 1);
        // C blocks nothing
        assert_eq!(scores["c"].score, 0.0);
        // D is independent
        assert_eq!(scores["d"].score, 0.0);
    }

    #[test]
    fn test_critical_path() {
        let g = make_graph();
        let (path, path_set) = compute_critical_path(&g);
        // Critical path: A -> B -> C (longest weighted chain)
        assert_eq!(path, vec!["a", "b", "c"]);
        assert!(path_set.contains("a"));
        assert!(path_set.contains("b"));
        assert!(path_set.contains("c"));
        assert!(!path_set.contains("d"));
    }

    #[test]
    fn test_bottlenecks() {
        let g = make_graph();
        let scores = compute_impact_scores(&g);
        let bottlenecks = compute_bottlenecks(&g, &scores, 10);
        // A is the top bottleneck (highest impact score)
        assert_eq!(bottlenecks[0].task_id, "a");
        assert_eq!(bottlenecks[0].fan_out, 1); // directly unblocks B
        assert_eq!(bottlenecks[1].task_id, "b");
    }

    #[test]
    fn test_closed_tasks_excluded() {
        let mut g = make_graph();
        g.nodes.get_mut("a").unwrap().status = "closed".into();
        let scores = compute_impact_scores(&g);
        assert!(!scores.contains_key("a"));
        // B still blocks C
        assert_eq!(scores["b"].score, 4.0);
    }

    #[test]
    fn test_dot_parsing() {
        let dot = r#"
digraph {
  "task-1" -> "task-2" [label="blocks"]
  "task-2" -> "task-3" [label="blocks"]
  "task-1" -> "task-4" [label="parent-child"]
}
"#;
        let edges = parse_blocking_edges_from_dot(dot);
        assert_eq!(edges.len(), 2);
        assert_eq!(edges[0], ("task-1".to_string(), "task-2".to_string()));
        assert_eq!(edges[1], ("task-2".to_string(), "task-3".to_string()));
    }
}
