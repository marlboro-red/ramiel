// Velocity analytics: harvest time-series data from bd history and status.
//
// Builds DailySnapshot and LeadTimeSample collections from existing bd data
// without introducing new storage — all computed on the fly.

use std::collections::BTreeMap;

use anyhow::Result;
use chrono::NaiveDate;

use crate::beads::BeadsClient;
use crate::models::{DailySnapshot, LeadTimeSample, Task, VelocityData};

/// Harvest velocity data from the beads database.
///
/// Fetches all tasks and reconstructs daily snapshots + lead times from
/// created_at/updated_at timestamps. For closed tasks without explicit
/// closed_at in history, updated_at is used as a proxy.
pub async fn harvest(client: &BeadsClient) -> Result<VelocityData> {
    let (all_tasks, stats, epic_progress) = tokio::try_join!(
        client.list_all(),
        client.stats(),
        client.epic_status(),
    )?;

    let lead_times = compute_lead_times(&all_tasks);
    let snapshots = build_daily_snapshots(&all_tasks);

    Ok(VelocityData {
        snapshots,
        lead_times,
        epic_progress,
        current_stats: stats,
    })
}

/// Extract lead time samples from closed tasks.
///
/// For each closed task with a created_at timestamp, computes the time delta
/// to its close time. Uses updated_at as a proxy for closed_at since the
/// Task struct doesn't carry closed_at directly.
fn compute_lead_times(tasks: &[Task]) -> Vec<LeadTimeSample> {
    let mut samples = Vec::new();

    for task in tasks {
        if task.status != "closed" {
            continue;
        }

        let Some(ref created_str) = task.created_at else {
            continue;
        };
        // Use updated_at as close time proxy
        let Some(ref closed_str) = task.updated_at else {
            continue;
        };

        let Ok(created) = chrono::DateTime::parse_from_rfc3339(created_str)
            .or_else(|_| chrono::DateTime::parse_from_str(created_str, "%Y-%m-%dT%H:%M:%SZ"))
        else {
            continue;
        };
        let Ok(closed) = chrono::DateTime::parse_from_rfc3339(closed_str)
            .or_else(|_| chrono::DateTime::parse_from_str(closed_str, "%Y-%m-%dT%H:%M:%SZ"))
        else {
            continue;
        };

        let duration = closed.signed_duration_since(created);
        let hours = duration.num_minutes() as f64 / 60.0;

        if hours >= 0.0 {
            samples.push(LeadTimeSample {
                issue_id: task.id.clone(),
                created_at: created_str.clone(),
                closed_at: closed_str.clone(),
                lead_time_hours: hours,
            });
        }
    }

    samples.sort_by(|a, b| a.closed_at.cmp(&b.closed_at));
    samples
}

/// Build daily snapshots by reconstructing backlog state from task timestamps.
///
/// For each day between the earliest created_at and today, compute how many
/// tasks were open, in_progress, or closed on that day.
///
/// Approach: each task contributes to the timeline:
/// - created_at → appears as open (or in_progress if status was set immediately)
/// - For closed tasks, updated_at is used as the close date
/// - Between creation and close: counted as open/in_progress
/// - After close: counted as closed
fn build_daily_snapshots(tasks: &[Task]) -> Vec<DailySnapshot> {
    if tasks.is_empty() {
        return Vec::new();
    }

    // Parse all task dates and find the date range
    struct TaskEvent {
        created: NaiveDate,
        closed: Option<NaiveDate>,
    }

    let mut events = Vec::new();
    let mut earliest = NaiveDate::MAX;
    let mut latest = NaiveDate::MIN;

    for task in tasks {
        let Some(ref created_str) = task.created_at else {
            continue;
        };
        let Some(created) = parse_date(created_str) else {
            continue;
        };

        let closed = if task.status == "closed" {
            task.updated_at.as_deref().and_then(parse_date)
        } else {
            None
        };

        if created < earliest {
            earliest = created;
        }
        let end = closed.unwrap_or(created);
        if end > latest {
            latest = end;
        }

        events.push(TaskEvent { created, closed });
    }

    // Also include today as the latest date
    let today = chrono::Local::now().date_naive();
    if today > latest {
        latest = today;
    }

    if earliest > latest {
        return Vec::new();
    }

    // Build daily delta map: for each day, track net changes
    // opened_on[date] = count of tasks created on that date
    // closed_on[date] = count of tasks closed on that date
    let mut opened_on: BTreeMap<NaiveDate, u64> = BTreeMap::new();
    let mut closed_on: BTreeMap<NaiveDate, u64> = BTreeMap::new();

    for event in &events {
        *opened_on.entry(event.created).or_default() += 1;
        if let Some(close_date) = event.closed {
            *closed_on.entry(close_date).or_default() += 1;
        }
    }

    // Walk through each day and accumulate state
    let mut snapshots = Vec::new();
    let mut cumulative_opened: u64 = 0;
    let mut cumulative_closed: u64 = 0;

    let mut current = earliest;
    while current <= latest {
        cumulative_opened += opened_on.get(&current).copied().unwrap_or(0);
        cumulative_closed += closed_on.get(&current).copied().unwrap_or(0);

        let open = cumulative_opened.saturating_sub(cumulative_closed);

        snapshots.push(DailySnapshot {
            date: current.format("%Y-%m-%d").to_string(),
            open,
            in_progress: 0, // Not distinguishable from open without per-task history
            closed: cumulative_closed,
        });

        current += chrono::Duration::days(1);
    }

    snapshots
}

/// Parse a datetime string to a NaiveDate, handling common formats.
fn parse_date(s: &str) -> Option<NaiveDate> {
    // Try ISO 8601 / RFC 3339 datetime first
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(dt.date_naive());
    }
    // Try without timezone
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%SZ") {
        return Some(dt.date());
    }
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S") {
        return Some(dt.date());
    }
    // Try date-only
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

// ── Velocity metrics computation ─────────────────────────────────────────────

/// Computed velocity metrics derived from VelocityData.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct VelocityMetrics {
    /// Closed issues per week (most recent weeks first).
    pub weekly_throughput: Vec<WeeklyCount>,
    /// Rolling 4-week average throughput.
    pub avg_throughput_4w: f64,
    /// Net backlog change per week (created - closed). Positive = growing.
    pub weekly_backlog_delta: Vec<WeeklyCount>,
    /// Mean lead time in hours (across all closed issues).
    pub mean_lead_time_hours: f64,
    /// 90th percentile lead time in hours.
    pub p90_lead_time_hours: f64,
    /// Epic burndown snapshots: current progress for each epic.
    pub epic_burndown: Vec<EpicBurndown>,
}

/// A count associated with a calendar week.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct WeeklyCount {
    pub week: String, // "YYYY-Www" ISO week
    pub count: i64,
}

/// Burndown progress for a single epic.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct EpicBurndown {
    pub epic_id: String,
    pub epic_title: String,
    pub total: u64,
    pub closed: u64,
    pub progress_pct: f64,
}

/// Compute velocity metrics from harvested data.
pub fn compute_metrics(data: &VelocityData) -> VelocityMetrics {
    let weekly_throughput = compute_weekly_throughput(&data.snapshots);
    let avg_throughput_4w = rolling_avg(&weekly_throughput, 4);
    let weekly_backlog_delta = compute_weekly_backlog_delta(&data.snapshots);
    let (mean_lt, p90_lt) = compute_lead_time_stats(&data.lead_times);

    let epic_burndown: Vec<EpicBurndown> = data
        .epic_progress
        .iter()
        .map(|e| EpicBurndown {
            epic_id: e.id.clone(),
            epic_title: e.title.clone(),
            total: e.total_children,
            closed: e.closed_children,
            progress_pct: e.progress_pct,
        })
        .collect();

    VelocityMetrics {
        weekly_throughput,
        avg_throughput_4w,
        weekly_backlog_delta,
        mean_lead_time_hours: mean_lt,
        p90_lead_time_hours: p90_lt,
        epic_burndown,
    }
}

/// Compute closed-per-week from daily snapshots.
fn compute_weekly_throughput(snapshots: &[DailySnapshot]) -> Vec<WeeklyCount> {
    if snapshots.is_empty() {
        return Vec::new();
    }

    let mut weekly: BTreeMap<String, i64> = BTreeMap::new();
    let mut prev_closed: u64 = 0;

    for snap in snapshots {
        let Some(date) = NaiveDate::parse_from_str(&snap.date, "%Y-%m-%d").ok() else {
            continue;
        };
        let iso_week = date.format("%G-W%V").to_string();
        let delta = snap.closed as i64 - prev_closed as i64;
        *weekly.entry(iso_week).or_default() += delta;
        prev_closed = snap.closed;
    }

    weekly
        .into_iter()
        .map(|(week, count)| WeeklyCount { week, count })
        .collect()
}

/// Compute net backlog change per week (opened - closed delta).
fn compute_weekly_backlog_delta(snapshots: &[DailySnapshot]) -> Vec<WeeklyCount> {
    if snapshots.is_empty() {
        return Vec::new();
    }

    // For each week, track the net change in open count
    let mut weekly: BTreeMap<String, i64> = BTreeMap::new();

    // Group snapshots by week and take the last snapshot of each week
    let mut week_snapshots: BTreeMap<String, &DailySnapshot> = BTreeMap::new();
    for snap in snapshots {
        let Some(date) = NaiveDate::parse_from_str(&snap.date, "%Y-%m-%d").ok() else {
            continue;
        };
        let iso_week = date.format("%G-W%V").to_string();
        week_snapshots.insert(iso_week, snap);
    }

    let weeks: Vec<_> = week_snapshots.into_iter().collect();
    for i in 0..weeks.len() {
        let (ref week, snap) = weeks[i];
        if i == 0 {
            // First week: delta is the initial open count
            weekly.insert(week.clone(), snap.open as i64);
        } else {
            let prev = weeks[i - 1].1;
            let delta = snap.open as i64 - prev.open as i64;
            weekly.insert(week.clone(), delta);
        }
    }

    weekly
        .into_iter()
        .map(|(week, count)| WeeklyCount { week, count })
        .collect()
}

/// Compute mean and p90 lead time from samples.
fn compute_lead_time_stats(samples: &[LeadTimeSample]) -> (f64, f64) {
    if samples.is_empty() {
        return (0.0, 0.0);
    }

    let mut hours: Vec<f64> = samples.iter().map(|s| s.lead_time_hours).collect();
    hours.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let mean = hours.iter().sum::<f64>() / hours.len() as f64;
    let p90_idx = ((hours.len() as f64) * 0.9).ceil() as usize - 1;
    let p90 = hours[p90_idx.min(hours.len() - 1)];

    (mean, p90)
}

/// Rolling average of the last N weeks' counts.
fn rolling_avg(weekly: &[WeeklyCount], n: usize) -> f64 {
    if weekly.is_empty() {
        return 0.0;
    }
    let start = weekly.len().saturating_sub(n);
    let slice = &weekly[start..];
    let sum: i64 = slice.iter().map(|w| w.count).sum();
    sum as f64 / slice.len() as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::LeadTimeSample;

    #[test]
    fn test_lead_time_stats_empty() {
        let (mean, p90) = compute_lead_time_stats(&[]);
        assert_eq!(mean, 0.0);
        assert_eq!(p90, 0.0);
    }

    #[test]
    fn test_lead_time_stats() {
        let samples: Vec<LeadTimeSample> = (1..=10)
            .map(|i| LeadTimeSample {
                issue_id: format!("t-{}", i),
                created_at: String::new(),
                closed_at: String::new(),
                lead_time_hours: i as f64 * 10.0,
            })
            .collect();

        let (mean, p90) = compute_lead_time_stats(&samples);
        assert!((mean - 55.0).abs() < 0.01); // (10+20+...+100)/10 = 55
        assert!((p90 - 90.0).abs() < 0.01); // 90th percentile
    }

    #[test]
    fn test_weekly_throughput() {
        let snapshots = vec![
            DailySnapshot { date: "2026-03-09".into(), open: 5, in_progress: 0, closed: 0 },
            DailySnapshot { date: "2026-03-10".into(), open: 5, in_progress: 0, closed: 0 },
            DailySnapshot { date: "2026-03-11".into(), open: 4, in_progress: 0, closed: 1 },
            DailySnapshot { date: "2026-03-16".into(), open: 3, in_progress: 0, closed: 2 },
            DailySnapshot { date: "2026-03-17".into(), open: 2, in_progress: 0, closed: 3 },
        ];

        let weekly = compute_weekly_throughput(&snapshots);
        assert!(!weekly.is_empty());
        // Total closed across all weeks should be 3
        let total: i64 = weekly.iter().map(|w| w.count).sum();
        assert_eq!(total, 3);
    }

    #[test]
    fn test_rolling_avg() {
        let weekly = vec![
            WeeklyCount { week: "2026-W09".into(), count: 2 },
            WeeklyCount { week: "2026-W10".into(), count: 4 },
            WeeklyCount { week: "2026-W11".into(), count: 6 },
            WeeklyCount { week: "2026-W12".into(), count: 8 },
        ];

        let avg = rolling_avg(&weekly, 4);
        assert!((avg - 5.0).abs() < 0.01); // (2+4+6+8)/4

        let avg2 = rolling_avg(&weekly, 2);
        assert!((avg2 - 7.0).abs() < 0.01); // (6+8)/2
    }

    #[test]
    fn test_parse_date() {
        assert!(parse_date("2026-03-17T05:53:16Z").is_some());
        assert!(parse_date("2026-03-17T05:53:16+00:00").is_some());
        assert!(parse_date("2026-03-17").is_some());
        assert!(parse_date("invalid").is_none());
    }

    #[test]
    fn test_compute_lead_times() {
        let tasks = vec![
            Task {
                id: "t-1".into(),
                title: "Open".into(),
                status: "open".into(),
                priority: None,
                issue_type: None,
                owner: None,
                parent: None,
                labels: None,
                due: None,
                created_at: Some("2026-03-10T00:00:00Z".into()),
                updated_at: Some("2026-03-15T00:00:00Z".into()),
            },
            Task {
                id: "t-2".into(),
                title: "Closed".into(),
                status: "closed".into(),
                priority: None,
                issue_type: None,
                owner: None,
                parent: None,
                labels: None,
                due: None,
                created_at: Some("2026-03-10T00:00:00Z".into()),
                updated_at: Some("2026-03-12T00:00:00Z".into()),
            },
        ];

        let samples = compute_lead_times(&tasks);
        assert_eq!(samples.len(), 1); // only closed task
        assert_eq!(samples[0].issue_id, "t-2");
        assert!((samples[0].lead_time_hours - 48.0).abs() < 0.01); // 2 days
    }

    #[test]
    fn test_build_daily_snapshots() {
        let tasks = vec![
            Task {
                id: "t-1".into(),
                title: "A".into(),
                status: "open".into(),
                priority: None,
                issue_type: None,
                owner: None,
                parent: None,
                labels: None,
                due: None,
                created_at: Some("2026-03-10T00:00:00Z".into()),
                updated_at: Some("2026-03-10T00:00:00Z".into()),
            },
            Task {
                id: "t-2".into(),
                title: "B".into(),
                status: "closed".into(),
                priority: None,
                issue_type: None,
                owner: None,
                parent: None,
                labels: None,
                due: None,
                created_at: Some("2026-03-10T00:00:00Z".into()),
                updated_at: Some("2026-03-12T00:00:00Z".into()),
            },
        ];

        let snapshots = build_daily_snapshots(&tasks);
        assert!(!snapshots.is_empty());
        // On 2026-03-10: 2 opened, 0 closed → open=2
        assert_eq!(snapshots[0].date, "2026-03-10");
        assert_eq!(snapshots[0].open, 2);
        assert_eq!(snapshots[0].closed, 0);
        // On 2026-03-12: 2 opened, 1 closed → open=1
        let day12 = snapshots.iter().find(|s| s.date == "2026-03-12").unwrap();
        assert_eq!(day12.open, 1);
        assert_eq!(day12.closed, 1);
    }
}
