/**
 * API client for ramiel-web backend.
 */
const API = (() => {
  const BASE = '/api';

  async function request(path, options = {}) {
    const res = await fetch(BASE + path, options);
    if (!res.ok) {
      let msg = `HTTP ${res.status}`;
      try {
        const body = await res.json();
        if (body.error) msg = body.error;
      } catch (_) {}
      throw new Error(msg);
    }
    return res.json();
  }

  return {
    /** GET /api/tasks?status=...&label=... */
    getTasks(status, label) {
      const params = new URLSearchParams();
      if (status) params.set('status', status);
      if (label) params.set('label', label);
      const qs = params.toString();
      return request('/tasks' + (qs ? '?' + qs : ''));
    },

    /** GET /api/tasks/ready */
    getReadyTasks() {
      return request('/tasks/ready');
    },

    /** GET /api/tasks/blocked */
    getBlockedTasks() {
      return request('/tasks/blocked');
    },

    /** GET /api/tasks/:id */
    getTask(id) {
      return request(`/tasks/${encodeURIComponent(id)}`);
    },

    /** GET /api/search?q=... */
    search(q) {
      return request(`/search?q=${encodeURIComponent(q)}`);
    },

    /** GET /api/query?q=... */
    query(q) {
      return request(`/query?q=${encodeURIComponent(q)}`);
    },

    /** GET /api/labels */
    getLabels() {
      return request('/labels');
    },

    /** POST /api/tasks/:id/labels */
    addLabel(id, label) {
      return request(`/tasks/${encodeURIComponent(id)}/labels`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ label }),
      });
    },

    /** DELETE /api/tasks/:id/labels/:label */
    removeLabel(id, label) {
      return request(
        `/tasks/${encodeURIComponent(id)}/labels/${encodeURIComponent(label)}`,
        { method: 'DELETE' }
      );
    },

    /** GET /api/tasks/:id/comments */
    getComments(id) {
      return request(`/tasks/${encodeURIComponent(id)}/comments`);
    },

    /** POST /api/tasks/:id/comments */
    addComment(id, body) {
      return request(`/tasks/${encodeURIComponent(id)}/comments`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ body }),
      });
    },

    /** GET /api/tasks/:id/deps?direction=both */
    getDeps(id, direction = 'both') {
      return request(`/tasks/${encodeURIComponent(id)}/deps?direction=${encodeURIComponent(direction)}`);
    },

    /** GET /api/tasks/:id/deps/tree?direction=down&max_depth=5 */
    getDepTree(id, direction = 'down', maxDepth) {
      const params = new URLSearchParams({ direction });
      if (maxDepth != null) params.set('max_depth', maxDepth);
      return request(`/tasks/${encodeURIComponent(id)}/deps/tree?${params}`);
    },

    /** POST /api/tasks/:id/deps  { target_id, dep_type } */
    addDep(id, targetId, depType) {
      return request(`/tasks/${encodeURIComponent(id)}/deps`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ target_id: targetId, dep_type: depType }),
      });
    },

    /** DELETE /api/tasks/:id/deps/:dep_id */
    removeDep(id, depId) {
      return request(
        `/tasks/${encodeURIComponent(id)}/deps/${encodeURIComponent(depId)}`,
        { method: 'DELETE' }
      );
    },

    /** GET /api/deps/cycles */
    getDepCycles() {
      return request('/deps/cycles');
    },

    /** POST /api/tasks  { title, type?, priority?, parent?, description?, labels? } */
    createTask(data) {
      return request('/tasks', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(data),
      });
    },

    /** PATCH /api/tasks/:id  { title?, priority?, status?, type?, assignee?, description?, notes? } */
    updateTask(id, changes) {
      return request(`/tasks/${encodeURIComponent(id)}`, {
        method: 'PATCH',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(changes),
      });
    },

    /** POST /api/tasks/:id/claim */
    claimTask(id) {
      return request(`/tasks/${encodeURIComponent(id)}/claim`, { method: 'POST' });
    },

    /** POST /api/tasks/:id/close  { reason? } */
    closeTask(id, reason) {
      return request(`/tasks/${encodeURIComponent(id)}/close`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(reason ? { reason } : {}),
      });
    },

    /** POST /api/tasks/:id/reopen */
    reopenTask(id) {
      return request(`/tasks/${encodeURIComponent(id)}/reopen`, { method: 'POST' });
    },

    /** GET /api/graph?format=json  — full project graph */
    getFullGraph() {
      return request('/graph?format=json');
    },

    /** GET /api/graph/:id?format=json&depth=2&direction=both */
    getGraph(id, depth = 2, direction = 'both') {
      const params = new URLSearchParams({ format: 'json', depth, direction });
      return request(`/graph/${encodeURIComponent(id)}?${params}`);
    },

    /** GET /api/tasks/stale?days=N — stale tasks with severity classification */
    getStaleTasks(days = 14) {
      return request(`/tasks/stale?days=${days}`);
    },

    /** GET /api/triage — actionable triage suggestions for stale tasks */
    getTriageSuggestions() {
      return request('/triage');
    },

    /** GET /api/tasks/ranked — ready tasks ranked by impact score */
    getRankedTasks() {
      return request('/tasks/ranked');
    },

    /** GET /api/bottlenecks — top bottleneck tasks */
    getBottlenecks() {
      return request('/bottlenecks');
    },

    /** GET /api/critical-path — critical path chain */
    getCriticalPath() {
      return request('/critical-path');
    },

    /** GET /api/velocity — aggregate velocity metrics */
    getVelocityMetrics() {
      return request('/velocity');
    },

    /** GET /api/velocity/history?weeks=N — weekly snapshots for charting */
    getVelocityHistory(weeks = 12) {
      return request(`/velocity/history?weeks=${weeks}`);
    },

    /** GET /api/epics/burndown — per-epic burndown data */
    getEpicsBurndown() {
      return request('/epics/burndown');
    },
  };
})();
