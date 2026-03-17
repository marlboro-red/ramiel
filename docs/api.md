# Web API Reference

The `ramiel-web` server exposes a REST API and WebSocket endpoint for task management.

## Server

```bash
ramiel-web [--port 7654] [--dir .]
```

- **Default port:** `7654`
- **CORS:** all origins, methods, and headers allowed
- **Static files:** served from `static/` directory at the root path

## REST Endpoints

### Tasks

#### List Tasks

```
GET /api/tasks
GET /api/tasks?status=ready&label=bug
```

Query parameters:
- `status` — filter by status: `ready`, `in_progress`, `blocked`, `all` (default: all)
- `label` — filter by label name

Returns: `Task[]`

#### List Ready Tasks

```
GET /api/tasks/ready
```

Returns tasks with no unresolved blockers.

Returns: `Task[]`

#### List Blocked Tasks

```
GET /api/tasks/blocked
```

Returns tasks that have unresolved blocking dependencies.

Returns: `Task[]`

#### Get Task Detail

```
GET /api/tasks/{id}
```

Returns enriched task with description, notes, and resolved dependencies.

Returns: `TaskDetail`

#### Stale Tasks

```
GET /api/tasks/stale
GET /api/tasks/stale?days=14
```

Query parameters:
- `days` — staleness threshold in days (default: `7`)

Returns tasks not updated within the threshold. Each result includes `staleness_days`, `last_activity_date`, and `severity` (`warning`, `stale`, or `abandoned`).

Returns: `StaleTask[]`

#### Ranked Tasks (by Impact)

```
GET /api/tasks/ranked
```

Returns ready tasks sorted by computed impact score (descending). Impact is calculated by fan-out through the blocking dependency graph, weighted by priority.

Returns: `RankedTask[]`

### Task Mutations

#### Create Task

```
POST /api/tasks
Content-Type: application/json

{
  "title": "Fix login bug",
  "type": "bug",
  "priority": 1,
  "parent": "parent-id",
  "description": "Users cannot log in when...",
  "labels": ["auth", "urgent"]
}
```

Required: `title`
Optional: `type`, `priority`, `parent`, `description`, `labels`

Returns: created `Task`

#### Update Task

```
PATCH /api/tasks/{id}
Content-Type: application/json

{
  "title": "Updated title",
  "priority": 0,
  "status": "in_progress",
  "type": "feature",
  "assignee": "user@example.com",
  "description": "New description",
  "notes": "Implementation notes"
}
```

All fields optional. Only provided fields are updated.

Returns: updated `Task`

#### Claim Task

```
POST /api/tasks/{id}/claim
```

Sets status to `in_progress` and assigns to the current user.

Returns: updated `Task`

#### Close Task

```
POST /api/tasks/{id}/close
Content-Type: application/json

{
  "reason": "Completed: implemented the feature"
}
```

Optional: `reason`

Returns: updated `Task`

#### Reopen Task

```
POST /api/tasks/{id}/reopen
```

Reopens a closed task.

Returns: updated `Task`

### Search

#### Full-Text Search

```
GET /api/search?q=login+bug
```

Searches across task titles, descriptions, and other text fields.

Returns: `Task[]`

#### Expression Query

```
GET /api/query?q=status:open+priority:<2
```

Uses Beads expression syntax for structured queries.

Returns: `Task[]`

### Labels

#### List All Labels

```
GET /api/labels
```

Returns all labels used across the project.

Returns: `string[]`

#### Add Label

```
POST /api/tasks/{id}/labels
Content-Type: application/json

{
  "label": "frontend"
}
```

Returns: updated `Task`

#### Remove Label

```
DELETE /api/tasks/{id}/labels/{label}
```

Returns: updated `Task`

### Comments

#### List Comments

```
GET /api/tasks/{id}/comments
```

Returns: `Comment[]`

#### Add Comment

```
POST /api/tasks/{id}/comments
Content-Type: application/json

{
  "body": "This needs review before merging."
}
```

Returns: created `Comment`

### Dependencies

#### List Dependencies

```
GET /api/tasks/{id}/deps
GET /api/tasks/{id}/deps?direction=up
GET /api/tasks/{id}/deps/{dep_id}
```

Query parameters:
- `direction` — `up` (blockers), `down` (dependents), `both` (default)

Returns: `DepTask[]`

#### Dependency Tree

```
GET /api/tasks/{id}/deps/tree
GET /api/tasks/{id}/deps/tree?direction=down&max_depth=3
```

Query parameters:
- `direction` — `down` (default) or `up`
- `max_depth` — max traversal depth (default: unlimited)

Returns: nested tree structure of dependencies

#### Add Dependency

```
POST /api/tasks/{id}/deps
Content-Type: application/json

{
  "target_id": "other-task-id",
  "dep_type": "blocks"
}
```

`dep_type` values: `blocks`, `blocked-by`

Returns: updated dependency list

#### Remove Dependency

```
DELETE /api/tasks/{id}/deps/{dep_id}
```

Returns: updated dependency list

#### Detect Cycles

```
GET /api/deps/cycles
```

Finds circular dependencies in the task graph.

Returns: `string[][]` (arrays of task IDs forming cycles)

### Graph Visualization

#### Full Project Graph

```
GET /api/graph
GET /api/graph?format=html&depth=3
```

Query parameters:
- `format` — `json` (default), `html` (D3.js visualization), `dot` (Graphviz)
- `depth` — max traversal depth

#### Task-Centered Graph

```
GET /api/graph/{id}
GET /api/graph/{id}?format=html&depth=2&direction=both
```

Query parameters:
- `format` — `json` (default), `html`, `dot`
- `depth` — max traversal depth (default: `2`)
- `direction` — `up`, `down`, `both` (default)

**JSON format:**
```json
{
  "nodes": [
    {
      "id": "task-abc",
      "title": "Fix bug",
      "status": "open",
      "priority": 1,
      "type": "bug",
      "parent": null,
      "is_center": true
    }
  ],
  "edges": [
    {
      "source": "task-abc",
      "target": "task-def",
      "type": "blocks"
    }
  ],
  "center": "task-abc",
  "depth": 2
}
```

### Statistics

#### Aggregate Stats

```
GET /api/stats
```

Returns:
```json
{
  "total": 42,
  "open": 15,
  "in_progress": 8,
  "blocked": 5,
  "closed": 12,
  "deferred": 2,
  "ready": 10,
  "avg_lead_time_hours": 72.5
}
```

#### Grouped Counts

```
GET /api/stats/counts?group_by=status
GET /api/stats/counts?group_by=priority
GET /api/stats/counts?group_by=type
GET /api/stats/counts?group_by=assignee
GET /api/stats/counts?group_by=label
```

Returns: `{ [group_value]: count }`

#### Epic Progress

```
GET /api/epics
```

Returns:
```json
[
  {
    "id": "epic-abc",
    "title": "Auth Rewrite",
    "total_children": 12,
    "closed_children": 8,
    "progress_pct": 66.7
  }
]
```

### Critical Path

#### Bottlenecks

```
GET /api/bottlenecks
```

Returns tasks ranked by impact score — how much downstream work they unblock.

Returns: `RankedTask[]`

#### Critical Path

```
GET /api/critical-path
```

Returns the longest weighted path through the task dependency graph (Kahn's algorithm + longest-path DP).

Returns: `RankedTask[]` (ordered chain)

## WebSocket

```
GET /ws
```

Connect via WebSocket to receive real-time task update notifications.

### Message Format

Messages are JSON objects with `type` and `id` fields:

```json
{"type": "task_created", "id": "task-abc"}
{"type": "task_updated", "id": "task-abc"}
{"type": "task_closed", "id": "task-abc"}
{"type": "task_reopened", "id": "task-abc"}
```

The server polls for changes every 5 seconds and broadcasts to all connected clients when task status or priority changes are detected.

### Client Example

```javascript
const ws = new WebSocket("ws://localhost:7654/ws");
ws.onmessage = (event) => {
  const msg = JSON.parse(event.data);
  console.log(`${msg.type}: ${msg.id}`);
};
```

## Data Types

### Task

```json
{
  "id": "task-abc",
  "title": "Fix login bug",
  "status": "open",
  "priority": 1,
  "issue_type": "bug",
  "owner": "user@example.com",
  "parent": "epic-xyz",
  "labels": ["auth", "urgent"],
  "due": "2026-04-01",
  "created_at": "2026-03-15T10:00:00Z",
  "updated_at": "2026-03-16T14:30:00Z"
}
```

### TaskDetail

All `Task` fields plus:

```json
{
  "description": "Users cannot log in when...",
  "design": "Approach: refactor auth middleware...",
  "notes": "COMPLETED: auth flow. IN PROGRESS: tests.",
  "acceptance_criteria": "All login tests pass.",
  "dependencies": [
    {
      "id": "task-def",
      "title": "Refactor middleware",
      "status": "in_progress",
      "priority": 1,
      "dependency_type": "blocks"
    }
  ]
}
```

### RankedTask

```json
{
  "id": "task-abc",
  "title": "Fix login bug",
  "status": "open",
  "priority": 1,
  "impact_score": 24.0,
  "on_critical_path": true
}
```

### Comment

```json
{
  "author": "user@example.com",
  "body": "This needs review.",
  "created_at": "2026-03-16T14:30:00Z"
}
```

### Status Values

`open`, `in_progress`, `blocked`, `deferred`, `closed`

### Priority Levels

`0` (P0, highest) through `4` (P4, lowest). Default: `2`.

### Issue Types

`task`, `bug`, `feature`, `chore`, `epic`, `decision`
