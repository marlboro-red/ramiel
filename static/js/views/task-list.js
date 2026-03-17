/**
 * Task list view (/#/tasks).
 * Supports status tabs, label filtering, keyboard navigation.
 */
const TaskListView = (() => {
  // NGE label colors (hash-based from label string → index into palette)
  const LABEL_COLORS = [
    { bg: 'rgba(57,255,20,0.15)',   border: '#39FF14', text: '#39FF14' },
    { bg: 'rgba(255,107,0,0.15)',   border: '#FF6B00', text: '#FF6B00' },
    { bg: 'rgba(255,184,0,0.15)',   border: '#FFB800', text: '#FFB800' },
    { bg: 'rgba(255,32,32,0.15)',   border: '#FF2020', text: '#FF2020' },
    { bg: 'rgba(200,0,255,0.15)',   border: '#C800FF', text: '#C800FF' },
    { bg: 'rgba(0,200,255,0.15)',   border: '#00C8FF', text: '#00C8FF' },
    { bg: 'rgba(255,255,0,0.15)',   border: '#FFFF00', text: '#CCCC00' },
  ];

  function labelColor(label) {
    let hash = 0;
    for (let i = 0; i < label.length; i++) {
      hash = (hash * 31 + label.charCodeAt(i)) >>> 0;
    }
    return LABEL_COLORS[hash % LABEL_COLORS.length];
  }

  function escapeHtml(str) {
    if (!str) return '';
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function priorityHtml(p) {
    if (p == null) return '<span class="priority-badge">-</span>';
    return `<span class="priority-badge priority-${p}">${p}</span>`;
  }

  function statusPillHtml(status) {
    const cls = 'status-' + (status || 'open').toLowerCase().replace(/ /g, '_');
    return `<span class="status-pill ${cls}">${escapeHtml(status || 'open')}</span>`;
  }

  function labelPillHtml(label, clickable = true) {
    const c = labelColor(label);
    const style = `background:${c.bg};border:1px solid ${c.border};color:${c.text}`;
    const onclick = clickable
      ? `onclick="TaskListView.filterByLabel('${escapeHtml(label).replace(/'/g, "\\'")}')"`
      : '';
    return `<span class="label-pill" style="${style}" ${onclick}>${escapeHtml(label)}</span>`;
  }

  const SEVERITY_COLORS = {
    warning:   'var(--nerv-amber)',
    stale:     'var(--nerv-red)',
    abandoned: '#FF2020',
  };

  function staleBadgeHtml(staleMap, taskId) {
    const info = staleMap && staleMap[taskId];
    if (!info) return '';
    const color = SEVERITY_COLORS[info.severity] || 'var(--nerv-dim-green)';
    const label = info.severity === 'abandoned' ? 'ABN' : info.severity === 'stale' ? 'STL' : 'WRN';
    return `<span style="font-size:9px;padding:0 3px;border:1px solid ${color};color:${color};font-family:inherit" title="${info.staleness_days}d stale">${label} ${info.staleness_days}d</span>`;
  }

  let currentStatus = 'all';
  let currentLabel = null;
  let tasks = [];
  let staleMap = {};
  let selectedIdx = 0;

  function getStatusFromUrl(params) {
    const s = params.get('status');
    return s || 'all';
  }

  function getLabelFromUrl(params) {
    return params.get('label') || null;
  }

  function getSearchFromUrl(params) {
    return params.get('q') || null;
  }

  async function render(container, params) {
    currentStatus = getStatusFromUrl(params);
    currentLabel = getLabelFromUrl(params);
    const searchQ = getSearchFromUrl(params);

    container.innerHTML = buildShell(currentStatus, currentLabel, searchQ);
    attachKeyboardNav();

    const tbody = document.getElementById('task-table-body');
    if (!tbody) return;

    try {
      const [tasksResult, staleResult] = await Promise.allSettled([
        searchQ
          ? API.search(searchQ)
          : API.getTasks(
              currentStatus === 'all' ? undefined : currentStatus,
              currentLabel || undefined
            ),
        API.getStaleTasks(14),
      ]);
      tasks = tasksResult.status === 'fulfilled' ? tasksResult.value : [];
      const staleTasks = staleResult.status === 'fulfilled' ? staleResult.value : [];
      staleMap = {};
      staleTasks.forEach(s => { staleMap[s.id] = s; });
      renderRows(tbody, tasks);
    } catch (err) {
      tbody.innerHTML = `<tr><td colspan="8"><div class="banner banner-error">${escapeHtml(err.message)}</div></td></tr>`;
    }

    // Subscribe to live updates — re-render on any task event
    if (window._taskListUnsubscribe) window._taskListUnsubscribe();
    function onLiveUpdate(msg) {
      const updatedId = msg && msg.id;
      // Re-fetch then re-render, then pulse the updated row
      (async () => {
        try {
          const [freshResult, staleResult] = await Promise.allSettled([
            searchQ
              ? API.search(searchQ)
              : API.getTasks(
                  currentStatus === 'all' ? undefined : currentStatus,
                  currentLabel || undefined
                ),
            API.getStaleTasks(14),
          ]);
          tasks = freshResult.status === 'fulfilled' ? freshResult.value : tasks;
          const freshStale = staleResult.status === 'fulfilled' ? staleResult.value : [];
          staleMap = {};
          freshStale.forEach(s => { staleMap[s.id] = s; });
          const tb = document.getElementById('task-table-body');
          if (!tb) return;
          renderRows(tb, tasks);
          // Apply pulse to the updated/created row
          if (updatedId) {
            const row = tb.querySelector(`tr[data-id="${CSS.escape(updatedId)}"]`);
            if (row) {
              row.classList.remove('row-pulse');
              // Force reflow to restart animation
              void row.offsetWidth;
              row.classList.add('row-pulse');
            }
          }
        } catch (e) {}
      })();
    }
    if (window.LiveUpdateBus) {
      window.LiveUpdateBus.subscribe(onLiveUpdate);
      window._taskListUnsubscribe = () => window.LiveUpdateBus.unsubscribe(onLiveUpdate);
    }
  }

  function buildShell(status, label, searchQ) {
    const tabs = [
      { key: 'all', label: 'All' },
      { key: 'ready', label: 'Ready' },
      { key: 'in_progress', label: 'In Progress' },
      { key: 'blocked', label: 'Blocked' },
    ];

    const tabsHtml = tabs
      .map((t) => {
        const active = status === t.key ? 'active' : '';
        return `<button class="status-tab ${active}" onclick="TaskListView.switchTab('${t.key}')">${t.label}</button>`;
      })
      .join('');

    const titleText = searchQ ? `Search: "${escapeHtml(searchQ)}"` : 'Tasks';

    const labelBar = label
      ? `<div class="label-filter-bar">
           <span class="filter-label">Label:</span>
           ${labelPillHtml(label, false)}
           <button class="label-filter-clear" onclick="TaskListView.clearLabelFilter()">Clear</button>
         </div>`
      : '';

    return `
    <div class="view-header">
      <div class="view-title">${titleText}</div>
      ${searchQ ? '' : `<div class="status-tabs">${tabsHtml}</div>`}
    </div>
    ${labelBar}
    <table class="task-table" id="task-table">
      <thead>
        <tr>
          <th>P</th>
          <th>Status</th>
          <th>ID</th>
          <th>Title</th>
          <th>Age</th>
          <th>Type</th>
          <th>Owner</th>
          <th>Labels</th>
        </tr>
      </thead>
      <tbody id="task-table-body">
        <tr><td colspan="7"><div class="loading-state">[ LOADING... ]</div></td></tr>
      </tbody>
    </table>`;
  }

  function renderRows(tbody, taskList) {
    if (!taskList || taskList.length === 0) {
      tbody.innerHTML = `<tr><td colspan="8"><div class="empty-state">No tasks found.</div></td></tr>`;
      return;
    }

    tbody.innerHTML = taskList
      .map((t, i) => {
        const labelsHtml = (t.labels || [])
          .map((l) => labelPillHtml(l))
          .join(' ');
        return `
        <tr data-idx="${i}" data-id="${escapeHtml(t.id)}" onclick="TaskListView.openTask('${escapeHtml(t.id)}')">
          <td>${priorityHtml(t.priority)}</td>
          <td>${statusPillHtml(t.status)}</td>
          <td class="col-id">${escapeHtml(t.id)}</td>
          <td class="col-title">${escapeHtml(t.title)}</td>
          <td>${staleBadgeHtml(staleMap, t.id)}</td>
          <td class="col-type">${escapeHtml(t.issue_type || '')}</td>
          <td class="col-owner">${escapeHtml(t.owner || '')}</td>
          <td><div class="col-labels">${labelsHtml}</div></td>
        </tr>`;
      })
      .join('');

    selectedIdx = 0;
    highlightRow(0);
  }

  function highlightRow(idx) {
    const rows = document.querySelectorAll('#task-table-body tr[data-id]');
    rows.forEach((r, i) => {
      r.classList.toggle('selected', i === idx);
    });
    const row = rows[idx];
    if (row) row.scrollIntoView({ block: 'nearest' });
  }

  function attachKeyboardNav() {
    document.addEventListener('keydown', handleKey);
  }

  function handleKey(e) {
    // only when task-table exists (view is active)
    if (!document.getElementById('task-table')) {
      document.removeEventListener('keydown', handleKey);
      return;
    }
    // Don't hijack when typing in an input
    if (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA') return;

    const rows = document.querySelectorAll('#task-table-body tr[data-id]');
    if (!rows.length) return;

    if (e.key === 'j' || e.key === 'ArrowDown') {
      e.preventDefault();
      selectedIdx = Math.min(selectedIdx + 1, rows.length - 1);
      highlightRow(selectedIdx);
    } else if (e.key === 'k' || e.key === 'ArrowUp') {
      e.preventDefault();
      selectedIdx = Math.max(selectedIdx - 1, 0);
      highlightRow(selectedIdx);
    } else if (e.key === 'Enter') {
      const row = rows[selectedIdx];
      if (row) openTask(row.dataset.id);
    }
  }

  function openTask(id) {
    Router.navigate('/tasks/' + encodeURIComponent(id));
  }

  function switchTab(status) {
    const url = status === 'all' ? '/tasks' : `/tasks?status=${status}`;
    Router.navigate(url);
  }

  function filterByLabel(label) {
    Router.navigate(`/tasks?label=${encodeURIComponent(label)}`);
  }

  function clearLabelFilter() {
    Router.navigate('/tasks');
  }

  return { render, openTask, switchTab, filterByLabel, clearLabelFilter, labelPillHtml, labelColor };
})();
