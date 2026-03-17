//! Critical-path analysis over the task dependency DAG.
//!
//! Uses topological sort + longest weighted path to identify the sequence of
//! tasks that determines the minimum project completion time.

use std::collections::{HashMap, HashSet, VecDeque};

use anyhow::Result;

use crate::beads::BeadsClient;

/// Alias for clarity — task IDs are plain strings throughout the codebase.
pub type TaskId = String;

// ── Result type ──────────────────────────────────────────────────────────────

/// Result of critical-path analysis.
#[derive(Debug, Clone)]
pub struct CriticalPathResult {
    /// One longest path through the DAG, ordered start → end.
    pub path: Vec<TaskId>,
    /// For every task in the DAG: `true` when the task has zero slack
    /// (i.e., lies on *some* critical path).
    pub on_critical_path: HashMap<TaskId, bool>,
    /// Cycles that were detected and excluded from analysis.
    pub cycles_excluded: Vec<Vec<TaskId>>,
}

// ── Weight heuristic ─────────────────────────────────────────────────────────

/// Map task priority (0 = critical … 4 = low) to an effort/duration estimate.
///
/// Higher-priority tasks get a larger weight so they dominate scheduling.
/// Default (no priority or out-of-range) maps to the middle value (3.0).
pub fn priority_weight(priority: Option<i64>) -> f64 {
    match priority {
        Some(p) if (0..=4).contains(&p) => (5 - p) as f64,
        _ => 3.0,
    }
}

// ── Pure algorithm ───────────────────────────────────────────────────────────

/// Compute the critical path through a task dependency DAG.
///
/// # Arguments
///
/// * `tasks` — `task_id → priority` for every task in the DAG
/// * `edges` — `(blocker, blocked)` pairs: blocker must finish before blocked starts
/// * `cycles` — cycles from `bd dep cycles`; edges within cycles are excluded
///
/// # Returns
///
/// A [`CriticalPathResult`] containing one longest path, per-task critical-path
/// flags (based on zero-slack analysis), and the list of excluded cycles.
pub fn compute(
    tasks: &HashMap<TaskId, Option<i64>>,
    edges: &[(TaskId, TaskId)],
    cycles: &[Vec<TaskId>],
) -> CriticalPathResult {
    if tasks.is_empty() {
        return CriticalPathResult {
            path: vec![],
            on_critical_path: HashMap::new(),
            cycles_excluded: cycles.to_vec(),
        };
    }

    // ── 1. Cycle-edge exclusion set ──────────────────────────────────────────
    let cycle_edges = cycle_edge_set(cycles);

    // ── 2. Adjacency list + in-degree ────────────────────────────────────────
    let mut succ: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut in_deg: HashMap<&str, usize> = HashMap::new();

    for id in tasks.keys() {
        succ.entry(id.as_str()).or_default();
        in_deg.entry(id.as_str()).or_insert(0);
    }

    for (from, to) in edges {
        if !tasks.contains_key(from) || !tasks.contains_key(to) {
            continue;
        }
        if cycle_edges.contains(&(from.as_str(), to.as_str())) {
            continue;
        }
        succ.entry(from.as_str()).or_default().push(to.as_str());
        *in_deg.entry(to.as_str()).or_insert(0) += 1;
    }

    // ── 3. Topological sort (Kahn's algorithm) ──────────────────────────────
    let topo = kahn_sort(&succ, &in_deg);
    // Nodes absent from `topo` are trapped in undetected cycles — excluded.

    // ── 4. Forward pass: earliest start / earliest finish ───────────────────
    let mut es: HashMap<&str, f64> = HashMap::new();
    let mut ef: HashMap<&str, f64> = HashMap::new();
    let mut pred: HashMap<&str, Option<&str>> = HashMap::new();

    for &node in &topo {
        let start = *es.entry(node).or_insert(0.0);
        let w = priority_weight(tasks.get(node).copied().flatten());
        ef.insert(node, start + w);
        pred.entry(node).or_insert(None);

        let finish = start + w;
        for &s in succ.get(node).unwrap_or(&Vec::new()) {
            let cur = es.entry(s).or_insert(0.0);
            if finish > *cur {
                *cur = finish;
                pred.insert(s, Some(node));
            }
        }
    }

    // ── 5. Project duration ─────────────────────────────────────────────────
    let duration = topo
        .iter()
        .map(|n| *ef.get(n).unwrap_or(&0.0))
        .fold(0.0_f64, f64::max);

    // ── 6. Backward pass: latest finish / latest start ──────────────────────
    let mut ls: HashMap<&str, f64> = HashMap::new();

    for &node in topo.iter().rev() {
        let succs = succ.get(node).map(|v| v.as_slice()).unwrap_or(&[]);
        let late_finish = if succs.is_empty() {
            duration
        } else {
            succs
                .iter()
                .filter_map(|s| ls.get(s))
                .copied()
                .fold(f64::INFINITY, f64::min)
        };
        let w = priority_weight(tasks.get(node).copied().flatten());
        ls.insert(node, late_finish - w);
    }

    // ── 7. Slack → on_critical_path ─────────────────────────────────────────
    let eps = 1e-9;
    let mut on_cp: HashMap<TaskId, bool> = HashMap::new();

    for &node in &topo {
        let slack = (ls.get(node).unwrap_or(&0.0) - es.get(node).unwrap_or(&0.0)).abs();
        on_cp.insert(node.to_string(), slack < eps);
    }
    // Tasks not reachable in topo order are not on any critical path.
    for id in tasks.keys() {
        on_cp.entry(id.clone()).or_insert(false);
    }

    // ── 8. Trace one longest path back from the end ─────────────────────────
    let end_node = topo
        .iter()
        .max_by(|&&a, &&b| {
            ef.get(a)
                .unwrap_or(&0.0)
                .partial_cmp(ef.get(b).unwrap_or(&0.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .copied();

    let path = match end_node {
        Some(end) => {
            let mut p = vec![end];
            let mut cur = end;
            while let Some(Some(prev)) = pred.get(cur) {
                p.push(prev);
                cur = prev;
            }
            p.reverse();
            p.into_iter().map(|s| s.to_string()).collect()
        }
        None => vec![],
    };

    CriticalPathResult {
        path,
        on_critical_path: on_cp,
        cycles_excluded: cycles.to_vec(),
    }
}

// ── Async convenience ────────────────────────────────────────────────────────

/// Fetch task data via `bd` and compute the critical path.
///
/// Loads all non-closed tasks, extracts blocking edges from the DOT graph,
/// detects cycles, and delegates to [`compute`].
pub async fn compute_from_beads(client: &BeadsClient) -> Result<CriticalPathResult> {
    let (all_tasks, dot, cycles) = tokio::try_join!(
        client.list_all(),
        client.run_bd(&["graph", "--all", "--dot"]),
        client.dep_cycles(),
    )?;

    let tasks: HashMap<TaskId, Option<i64>> = all_tasks
        .iter()
        .filter(|t| t.status != "closed")
        .map(|t| (t.id.clone(), t.priority))
        .collect();

    let edges = parse_blocks_from_dot(&dot);

    Ok(compute(&tasks, &edges, &cycles))
}

// ── Internal helpers ─────────────────────────────────────────────────────────

/// Kahn's topological sort. Returns nodes in dependency order.
fn kahn_sort<'a>(
    succ: &HashMap<&'a str, Vec<&'a str>>,
    in_deg: &HashMap<&'a str, usize>,
) -> Vec<&'a str> {
    let mut deg = in_deg.clone();
    let mut queue: VecDeque<&str> = VecDeque::new();
    let mut order: Vec<&str> = Vec::with_capacity(deg.len());

    for (&node, &d) in &deg {
        if d == 0 {
            queue.push_back(node);
        }
    }
    while let Some(node) = queue.pop_front() {
        order.push(node);
        for &s in succ.get(node).unwrap_or(&Vec::new()) {
            let d = deg.get_mut(s).unwrap();
            *d -= 1;
            if *d == 0 {
                queue.push_back(s);
            }
        }
    }
    order
}

/// Build a set of directed edges that participate in the given cycles.
///
/// For cycle `[A, B, C]` the edges `A→B`, `B→C`, `C→A` are produced.
fn cycle_edge_set<'a>(cycles: &'a [Vec<String>]) -> HashSet<(&'a str, &'a str)> {
    let mut set = HashSet::new();
    for cycle in cycles {
        for pair in cycle.windows(2) {
            set.insert((pair[0].as_str(), pair[1].as_str()));
        }
        if cycle.len() >= 2 {
            if let (Some(last), Some(first)) = (cycle.last(), cycle.first()) {
                set.insert((last.as_str(), first.as_str()));
            }
        }
    }
    set
}

/// Parse `(blocker, blocked)` edges labelled `"blocks"` from Graphviz DOT output.
fn parse_blocks_from_dot(dot: &str) -> Vec<(TaskId, TaskId)> {
    let mut edges = Vec::new();
    for line in dot.lines() {
        let line = line.trim();
        let Some(arrow) = line.find("->") else {
            continue;
        };
        if !line.contains("label=\"blocks\"") {
            continue;
        }
        let source = line[..arrow].trim().trim_matches('"');
        let rest = &line[arrow + 2..];
        let end = rest.find('[').unwrap_or(rest.len());
        let target = rest[..end].trim().trim_matches('"').trim_matches(';');
        if !source.is_empty() && !target.is_empty() {
            edges.push((source.to_string(), target.to_string()));
        }
    }
    edges
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn tasks(ids: &[(&str, Option<i64>)]) -> HashMap<TaskId, Option<i64>> {
        ids.iter()
            .map(|(id, p)| (id.to_string(), *p))
            .collect()
    }

    fn edge(a: &str, b: &str) -> (TaskId, TaskId) {
        (a.to_string(), b.to_string())
    }

    // ── priority_weight ──────────────────────────────────────────────────────

    #[test]
    fn weight_mapping() {
        assert_eq!(priority_weight(Some(0)), 5.0);
        assert_eq!(priority_weight(Some(1)), 4.0);
        assert_eq!(priority_weight(Some(2)), 3.0);
        assert_eq!(priority_weight(Some(3)), 2.0);
        assert_eq!(priority_weight(Some(4)), 1.0);
        assert_eq!(priority_weight(None), 3.0);
        assert_eq!(priority_weight(Some(99)), 3.0);
    }

    // ── compute: edge cases ──────────────────────────────────────────────────

    #[test]
    fn empty_graph() {
        let r = compute(&HashMap::new(), &[], &[]);
        assert!(r.path.is_empty());
        assert!(r.on_critical_path.is_empty());
    }

    #[test]
    fn single_task() {
        let t = tasks(&[("a", Some(0))]);
        let r = compute(&t, &[], &[]);
        assert_eq!(r.path, vec!["a"]);
        assert!(r.on_critical_path["a"]);
    }

    #[test]
    fn two_independent_tasks() {
        // Two disconnected tasks — the higher-weight one determines the path.
        let t = tasks(&[("heavy", Some(0)), ("light", Some(4))]);
        let r = compute(&t, &[], &[]);
        // Both are on the critical path of their own component,
        // but only "heavy" defines the project duration.
        assert_eq!(r.path.len(), 1);
        assert_eq!(r.path[0], "heavy");
        assert!(r.on_critical_path["heavy"]);
        // "light" has positive slack (project duration = 5, its finish = 1).
        assert!(!r.on_critical_path["light"]);
    }

    // ── compute: chains ──────────────────────────────────────────────────────

    #[test]
    fn linear_chain() {
        // A(5) → B(4) → C(3)  total = 12
        let t = tasks(&[("a", Some(0)), ("b", Some(1)), ("c", Some(2))]);
        let e = vec![edge("a", "b"), edge("b", "c")];
        let r = compute(&t, &e, &[]);
        assert_eq!(r.path, vec!["a", "b", "c"]);
        assert!(r.on_critical_path["a"]);
        assert!(r.on_critical_path["b"]);
        assert!(r.on_critical_path["c"]);
    }

    // ── compute: diamonds / branching ────────────────────────────────────────

    #[test]
    fn diamond_selects_heavier_branch() {
        //     ┌─ B(5) ─┐
        // A(5)│         │→ D(3)
        //     └─ C(1) ─┘
        let t = tasks(&[
            ("a", Some(0)),
            ("b", Some(0)),
            ("c", Some(4)),
            ("d", Some(2)),
        ]);
        let e = vec![
            edge("a", "b"),
            edge("a", "c"),
            edge("b", "d"),
            edge("c", "d"),
        ];
        let r = compute(&t, &e, &[]);
        // A→B→D = 5+5+3 = 13;  A→C→D = 5+1+3 = 9
        assert_eq!(r.path, vec!["a", "b", "d"]);
        assert!(r.on_critical_path["a"]);
        assert!(r.on_critical_path["b"]);
        assert!(!r.on_critical_path["c"]);
        assert!(r.on_critical_path["d"]);
    }

    #[test]
    fn parallel_paths_same_weight() {
        // A(3) → B(3)   and   A(3) → C(3)   both total 6
        let t = tasks(&[("a", Some(2)), ("b", Some(2)), ("c", Some(2))]);
        let e = vec![edge("a", "b"), edge("a", "c")];
        let r = compute(&t, &e, &[]);
        // Both B and C have zero slack.
        assert!(r.on_critical_path["a"]);
        assert!(r.on_critical_path["b"]);
        assert!(r.on_critical_path["c"]);
        // Path picks one — either [a,b] or [a,c].
        assert_eq!(r.path.len(), 2);
        assert_eq!(r.path[0], "a");
    }

    // ── compute: cycle exclusion ─────────────────────────────────────────────

    #[test]
    fn cycle_edges_removed() {
        // Edges: A→B, B→C, B→A (cycle A,B)
        // After removing cycle edges (A→B, B→A): only B→C remains.
        let t = tasks(&[("a", Some(1)), ("b", Some(1)), ("c", Some(1))]);
        let e = vec![edge("a", "b"), edge("b", "c"), edge("b", "a")];
        let cycles = vec![vec!["a".to_string(), "b".to_string()]];

        let r = compute(&t, &e, &cycles);
        assert_eq!(r.cycles_excluded.len(), 1);
        // B→C survives; critical path is B→C.
        assert!(r.path.contains(&"b".to_string()));
        assert!(r.path.contains(&"c".to_string()));
    }

    // ── compute: disconnected components ─────────────────────────────────────

    #[test]
    fn disconnected_longer_component_wins() {
        // Component 1: A(5)→B(5) = 10
        // Component 2: C(1)→D(1) = 2
        let t = tasks(&[
            ("a", Some(0)),
            ("b", Some(0)),
            ("c", Some(4)),
            ("d", Some(4)),
        ]);
        let e = vec![edge("a", "b"), edge("c", "d")];
        let r = compute(&t, &e, &[]);
        assert_eq!(r.path, vec!["a", "b"]);
        assert!(r.on_critical_path["a"]);
        assert!(r.on_critical_path["b"]);
        assert!(!r.on_critical_path["c"]);
        assert!(!r.on_critical_path["d"]);
    }

    // ── compute: default priority ────────────────────────────────────────────

    #[test]
    fn none_priority_uses_default() {
        let t = tasks(&[("x", None)]);
        let r = compute(&t, &[], &[]);
        assert_eq!(r.path, vec!["x"]);
        assert!(r.on_critical_path["x"]);
    }

    // ── compute: tasks referenced only in edges ──────────────────────────────

    #[test]
    fn edge_with_unknown_task_ignored() {
        // Edge references "ghost" which is not in the task map.
        let t = tasks(&[("a", Some(0))]);
        let e = vec![edge("a", "ghost")];
        let r = compute(&t, &e, &[]);
        assert_eq!(r.path, vec!["a"]);
    }

    // ── parse_blocks_from_dot ────────────────────────────────────────────────

    #[test]
    fn dot_parser_extracts_blocks() {
        let dot = r#"
            digraph {
                "task-1" -> "task-2" [label="blocks"]
                "task-1" -> "task-3" [label="parent-child"]
                "task-4" -> "task-5" [label="blocks" style=dashed]
            }
        "#;
        let edges = parse_blocks_from_dot(dot);
        assert_eq!(edges.len(), 2);
        assert_eq!(edges[0], ("task-1".to_string(), "task-2".to_string()));
        assert_eq!(edges[1], ("task-4".to_string(), "task-5".to_string()));
    }

    #[test]
    fn dot_parser_empty() {
        assert!(parse_blocks_from_dot("").is_empty());
        assert!(parse_blocks_from_dot("digraph {}").is_empty());
    }

    // ── cycle_edge_set ───────────────────────────────────────────────────────

    #[test]
    fn cycle_set_closes_loop() {
        let cycles = vec![vec!["a".into(), "b".into(), "c".into()]];
        let set = cycle_edge_set(&cycles);
        assert!(set.contains(&("a", "b")));
        assert!(set.contains(&("b", "c")));
        assert!(set.contains(&("c", "a"))); // closing edge
        assert_eq!(set.len(), 3);
    }

    #[test]
    fn cycle_set_two_node_cycle() {
        let cycles = vec![vec!["x".into(), "y".into()]];
        let set = cycle_edge_set(&cycles);
        assert!(set.contains(&("x", "y")));
        assert!(set.contains(&("y", "x")));
        assert_eq!(set.len(), 2);
    }

    // ── larger graph ─────────────────────────────────────────────────────────

    #[test]
    fn complex_dag() {
        //        ┌─ B(4) ── D(3) ─┐
        // A(5) ──┤                 ├── F(5)
        //        └─ C(2) ── E(4) ─┘
        //
        // A→B→D→F = 5+4+3+5 = 17
        // A→C→E→F = 5+2+4+5 = 16
        let t = tasks(&[
            ("a", Some(0)),  // 5
            ("b", Some(1)),  // 4
            ("c", Some(3)),  // 2
            ("d", Some(2)),  // 3
            ("e", Some(1)),  // 4
            ("f", Some(0)),  // 5
        ]);
        let e = vec![
            edge("a", "b"),
            edge("a", "c"),
            edge("b", "d"),
            edge("c", "e"),
            edge("d", "f"),
            edge("e", "f"),
        ];
        let r = compute(&t, &e, &[]);
        assert_eq!(r.path, vec!["a", "b", "d", "f"]);
        assert!(r.on_critical_path["a"]);
        assert!(r.on_critical_path["b"]);
        assert!(!r.on_critical_path["c"]);
        assert!(r.on_critical_path["d"]);
        assert!(!r.on_critical_path["e"]);
        assert!(r.on_critical_path["f"]);
    }
}
