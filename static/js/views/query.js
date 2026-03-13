/**
 * Query builder view (/#/query)
 */
const QueryView = (() => {
  function escapeHtml(str) {
    if (!str) return '';
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function statusPillHtml(status) {
    const cls = 'status-' + (status || 'open').toLowerCase().replace(/ /g, '_');
    return `<span class="status-pill ${cls}">${escapeHtml(status || 'open')}</span>`;
  }

  function priorityHtml(p) {
    if (p == null) return '<span class="priority-badge">-</span>';
    return `<span class="priority-badge priority-${p}">${p}</span>`;
  }

  function render(container) {
    container.innerHTML = `
      <div>
        <div class="view-header">
          <div class="view-title">Query Builder</div>
        </div>

        <div class="query-layout">
          <!-- Left: input + results -->
          <div>
            <div class="query-input-area">
              <textarea
                id="query-input"
                class="query-textarea"
                placeholder="e.g. status=ready and priority<=2"
                rows="3"
              ></textarea>
              <div style="display:flex;gap:10px;align-items:center">
                <button class="btn" onclick="QueryView.runQuery()">Run Query</button>
                <button class="btn btn-sm" style="border-color:var(--text-muted);color:var(--text-muted)" onclick="QueryView.clearResults()">Clear</button>
                <span id="query-status" style="color:var(--text-muted);font-size:12px"></span>
              </div>
            </div>
            <div id="query-results"></div>
          </div>

          <!-- Right: syntax help -->
          <div>
            <div class="query-help-panel">
              <h4>Query Syntax</h4>

              <div class="help-row">
                <span class="help-expr">status=ready</span>
                <span class="help-desc">filter by status</span>
              </div>
              <div class="help-row">
                <span class="help-expr">status=in_progress</span>
                <span class="help-desc">in progress tasks</span>
              </div>
              <div class="help-row">
                <span class="help-expr">status=blocked</span>
                <span class="help-desc">blocked tasks</span>
              </div>
              <div class="help-row">
                <span class="help-expr">priority&lt;=2</span>
                <span class="help-desc">high priority</span>
              </div>
              <div class="help-row">
                <span class="help-expr">label=foo</span>
                <span class="help-desc">has label</span>
              </div>
              <div class="help-row">
                <span class="help-expr">owner=alice</span>
                <span class="help-desc">assigned to</span>
              </div>
              <div class="help-row">
                <span class="help-expr">type=task</span>
                <span class="help-desc">by issue type</span>
              </div>
              <div class="help-row">
                <span class="help-expr">title~"keyword"</span>
                <span class="help-desc">title contains</span>
              </div>
              <div class="help-row" style="margin-top:8px">
                <span class="help-expr">expr1 and expr2</span>
                <span class="help-desc">AND logic</span>
              </div>
              <div class="help-row">
                <span class="help-expr">expr1 or expr2</span>
                <span class="help-desc">OR logic</span>
              </div>
              <div class="help-row">
                <span class="help-expr">not expr</span>
                <span class="help-desc">negate</span>
              </div>
              <div class="help-row" style="margin-top:8px">
                <span class="help-expr">parent=PROJ-1</span>
                <span class="help-desc">children of task</span>
              </div>
              <div class="help-row">
                <span class="help-expr">blocked_by=PROJ-2</span>
                <span class="help-desc">blocked by task</span>
              </div>

              <div style="margin-top:16px;color:var(--text-muted);font-size:11px;line-height:1.6">
                Expressions are passed directly to <code>bd query</code>. Refer to <code>bd help query</code> for full syntax.
              </div>
            </div>
          </div>
        </div>
      </div>`;

    // Allow Ctrl+Enter to run
    const textarea = document.getElementById('query-input');
    if (textarea) {
      textarea.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
          e.preventDefault();
          runQuery();
        }
      });
    }
  }

  async function runQuery() {
    const input = document.getElementById('query-input');
    const resultsEl = document.getElementById('query-results');
    const statusEl = document.getElementById('query-status');
    if (!input || !resultsEl) return;

    const q = input.value.trim();
    if (!q) {
      statusEl && (statusEl.textContent = 'Enter a query expression.');
      return;
    }

    statusEl && (statusEl.textContent = 'Running...');
    resultsEl.innerHTML = `<div class="loading-state">[ QUERYING... ]</div>`;

    try {
      const tasks = await API.query(q);
      statusEl && (statusEl.textContent = `${tasks.length} result${tasks.length !== 1 ? 's' : ''}`);
      renderResults(resultsEl, tasks);
    } catch (err) {
      statusEl && (statusEl.textContent = '');
      resultsEl.innerHTML = `<div class="banner banner-error">${escapeHtml(err.message)}</div>`;
    }
  }

  function renderResults(container, tasks) {
    if (!tasks || tasks.length === 0) {
      container.innerHTML = `<div class="empty-state">No tasks matched.</div>`;
      return;
    }

    const rows = tasks
      .map((t) => {
        const labelsHtml = (t.labels || [])
          .map((l) => TaskListView.labelPillHtml(l))
          .join(' ');
        return `
        <tr onclick="Router.navigate('/tasks/${encodeURIComponent(t.id)}')" style="cursor:pointer">
          <td>${priorityHtml(t.priority)}</td>
          <td>${statusPillHtml(t.status)}</td>
          <td class="col-id">${escapeHtml(t.id)}</td>
          <td class="col-title">${escapeHtml(t.title)}</td>
          <td class="col-type">${escapeHtml(t.issue_type || '')}</td>
          <td class="col-owner" style="color:var(--nerv-amber)">${escapeHtml(t.owner || '')}</td>
          <td><div class="col-labels">${labelsHtml}</div></td>
        </tr>`;
      })
      .join('');

    container.innerHTML = `
      <table class="task-table">
        <thead>
          <tr>
            <th>P</th>
            <th>Status</th>
            <th>ID</th>
            <th>Title</th>
            <th>Type</th>
            <th>Owner</th>
            <th>Labels</th>
          </tr>
        </thead>
        <tbody>${rows}</tbody>
      </table>`;
  }

  function clearResults() {
    const resultsEl = document.getElementById('query-results');
    const statusEl = document.getElementById('query-status');
    if (resultsEl) resultsEl.innerHTML = '';
    if (statusEl) statusEl.textContent = '';
    const input = document.getElementById('query-input');
    if (input) input.value = '';
  }

  return { render, runQuery, clearResults };
})();
