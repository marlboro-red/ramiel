/**
 * Task detail view (/#/tasks/:id)
 * Shows full metadata, labels (with remove + add w/ autocomplete), comments.
 */
const TaskDetailView = (() => {
  let currentId = null;
  let allLabels = [];
  let depSearchTimer = null;

  function escapeHtml(str) {
    if (!str) return '';
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function labelColor(label) {
    return TaskListView.labelColor(label);
  }

  function labelPillHtml(label, withRemove) {
    const c = labelColor(label);
    const style = `background:${c.bg};border:1px solid ${c.border};color:${c.text}`;
    const removeBtn = withRemove
      ? `<button class="remove-label" onclick="TaskDetailView.removeLabel('${escapeHtml(label).replace(/'/g, "\\'")}')">×</button>`
      : '';
    return `<span class="label-pill" style="${style}">${escapeHtml(label)}${removeBtn}</span>`;
  }

  function statusPillHtml(status) {
    const cls = 'status-' + (status || 'open').toLowerCase().replace(/ /g, '_');
    return `<span class="status-pill ${cls}">${escapeHtml(status || 'open')}</span>`;
  }

  function priorityHtml(p) {
    if (p == null) return '-';
    return `<span class="priority-badge priority-${p}">${p}</span>`;
  }

  async function render(container, id) {
    currentId = id;
    container.innerHTML = `
      <div>
        <div class="detail-back" onclick="history.back()">&#8592; Back</div>
        <div class="loading-state" id="detail-loading">[ LOADING... ]</div>
      </div>`;

    try {
      const [task, comments, deps, cycles] = await Promise.all([
        API.getTask(id),
        API.getComments(id).catch(() => []),
        API.getDeps(id, 'both').catch(() => []),
        API.getDepCycles().catch(() => []),
      ]);
      allLabels = await API.getLabels().catch(() => []);
      renderDetail(container, task, comments, deps, cycles);
    } catch (err) {
      container.innerHTML = `<div class="banner banner-error">${escapeHtml(err.message)}</div>`;
    }
  }

  // ── Dep group definitions ──────────────────────────────────────────────────

  const DEP_GROUPS = [
    { key: 'blocked-by',  label: 'Blocked by',   test: (d) => d.dependency_type === 'blocks'        && d.direction === 'down' },
    { key: 'blocks',      label: 'Blocks',        test: (d) => d.dependency_type === 'blocks'        && d.direction === 'up'   },
    { key: 'parent',      label: 'Parent',        test: (d) => d.dependency_type === 'parent-child'  && d.direction === 'down' },
    { key: 'child-of',    label: 'Children',      test: (d) => d.dependency_type === 'parent-child'  && d.direction === 'up'   },
    { key: 'tracks',      label: 'Tracks',        test: (d) => d.dependency_type === 'tracks'        && d.direction === 'down' },
    { key: 'tracked-by',  label: 'Tracked by',    test: (d) => d.dependency_type === 'tracks'        && d.direction === 'up'   },
    { key: 'related',     label: 'Related',       test: (d) => ['related','relates-to'].includes(d.dependency_type) },
    { key: 'caused-by',   label: 'Caused by',     test: (d) => d.dependency_type === 'caused-by'                               },
    { key: 'validates',   label: 'Validates',     test: (d) => d.dependency_type === 'validates'                               },
    { key: 'supersedes',  label: 'Supersedes',    test: (d) => d.dependency_type === 'supersedes'                              },
    { key: 'other',       label: 'Other',         test: () => true },
  ];

  function classifyDeps(rawDeps) {
    const groups = {};
    DEP_GROUPS.forEach((g) => { groups[g.key] = []; });
    (rawDeps || []).forEach((d) => {
      for (const g of DEP_GROUPS) {
        if (g.test(d)) { groups[g.key].push(d); break; }
      }
    });
    return groups;
  }

  function renderDepGroups(taskId, rawDeps) {
    const groups = classifyDeps(rawDeps);
    const parts = DEP_GROUPS.map((g) => {
      const items = groups[g.key];
      if (!items || items.length === 0) return '';
      return `
        <div class="dep-group">
          <div class="dep-group-label">${escapeHtml(g.label)}</div>
          ${items.map((d) => `
          <div class="dep-item">
            <a class="dep-id" href="/#/tasks/${encodeURIComponent(d.id)}">${escapeHtml(d.id)}</a>
            <span class="dep-title">${escapeHtml(d.title || '')}</span>
            ${d.status ? statusPillHtml(d.status) : ''}
            <button class="btn-remove-dep" title="Remove dependency"
              onclick="TaskDetailView.removeDep(${JSON.stringify(taskId)}, ${JSON.stringify(d.id)})">×</button>
          </div>`).join('')}
        </div>`;
    }).join('');
    return parts || '<span style="color:var(--text-muted);font-size:12px">None</span>';
  }

  // ── Inline editing helpers ─────────────────────────────────────────────────

  const ISSUE_TYPES = ['task', 'bug', 'feature', 'chore', 'epic', 'decision'];
  const STATUSES    = ['open', 'in_progress', 'blocked', 'deferred', 'closed'];

  function flashEl(el, success) {
    el.style.transition = 'background 0.1s';
    el.style.background = success ? 'rgba(57,255,20,0.15)' : 'rgba(255,32,32,0.15)';
    setTimeout(() => { el.style.background = ''; }, 600);
  }

  async function patchField(field, value, el) {
    try {
      await API.updateTask(currentId, { [field]: value });
      flashEl(el, true);
    } catch (err) {
      flashEl(el, false);
      showBanner(err.message, 'error');
      throw err;
    }
  }

  function makeEditableText(el, field) {
    el.title = 'Click to edit';
    el.style.cursor = 'text';
    el.addEventListener('dblclick', async () => {
      const orig = el.textContent;
      el.contentEditable = 'true';
      el.style.outline = '1px solid var(--nerv-orange)';
      el.focus();

      const finish = async () => {
        el.contentEditable = 'false';
        el.style.outline = '';
        const newVal = el.textContent.trim();
        if (newVal && newVal !== orig) {
          try { await patchField(field, newVal, el); }
          catch (_) { el.textContent = orig; }
        } else {
          el.textContent = orig;
        }
      };

      el.onblur  = finish;
      el.onkeydown = (e) => {
        if (e.key === 'Enter') { e.preventDefault(); el.blur(); }
        if (e.key === 'Escape') { el.textContent = orig; el.blur(); }
      };
    });
  }

  function makeSelectField(el, field, options) {
    const select = document.createElement('select');
    select.className = 'filter-select';
    select.style.fontSize = 'var(--font-size-sm)';
    options.forEach(o => {
      const opt = document.createElement('option');
      opt.value = o;
      opt.textContent = o;
      if (el.textContent.trim() === o) opt.selected = true;
      select.appendChild(opt);
    });
    select.onchange = async () => {
      try {
        await patchField(field, select.value, select);
      } catch (_) {}
    };
    el.replaceWith(select);
    return select;
  }

  function renderActionButtons(task) {
    const isClosed = task.status === 'closed';
    const isClaimed = !!task.owner;
    return `
      <div id="action-buttons" style="display:flex;gap:.5rem;flex-wrap:wrap;margin-top:.5rem">
        ${!isClosed ? `
          <button class="btn" id="btn-claim" title="Set status to in_progress and assign to yourself">
            ◆ Claim
          </button>
          <button class="btn" id="btn-close" style="color:var(--nerv-red);border-color:var(--nerv-red)" title="Close this task">
            ■ Close
          </button>
        ` : `
          <button class="btn" id="btn-reopen" style="color:var(--nerv-orange);border-color:var(--nerv-orange)" title="Reopen this task">
            ◇ Reopen
          </button>
        `}
      </div>
    `;
  }

  function attachActionHandlers(task) {
    const claimBtn  = document.getElementById('btn-claim');
    const closeBtn  = document.getElementById('btn-close');
    const reopenBtn = document.getElementById('btn-reopen');

    if (claimBtn) {
      claimBtn.addEventListener('click', async () => {
        claimBtn.disabled = true;
        try {
          await API.claimTask(currentId);
          flashEl(claimBtn, true);
          showBanner('Claimed — status set to in_progress', 'success');
          // Refresh detail
          const task = await API.getTask(currentId);
          const statusEl = document.getElementById('inline-status');
          if (statusEl) statusEl.value = task.status;
          const ownerEl = document.getElementById('inline-owner');
          if (ownerEl) ownerEl.textContent = task.owner || '-';
        } catch (err) {
          flashEl(claimBtn, false);
          showBanner(err.message, 'error');
          claimBtn.disabled = false;
        }
      });
    }

    if (closeBtn) {
      closeBtn.addEventListener('click', async () => {
        const reason = prompt('Close reason (optional):');
        if (reason === null) return; // cancelled
        closeBtn.disabled = true;
        try {
          await API.closeTask(currentId, reason || undefined);
          showBanner('Task closed', 'success');
          // Re-render
          const task = await API.getTask(currentId);
          const comments = await API.getComments(currentId).catch(() => []);
          const deps = await API.getDeps(currentId, 'both').catch(() => []);
          const cycles = await API.getDepCycles().catch(() => []);
          const container = document.getElementById('main-content').querySelector('#app-view');
          if (container) renderDetail(container, task, comments, deps, cycles);
        } catch (err) {
          closeBtn.disabled = false;
          showBanner(err.message, 'error');
        }
      });
    }

    if (reopenBtn) {
      reopenBtn.addEventListener('click', async () => {
        reopenBtn.disabled = true;
        try {
          await API.reopenTask(currentId);
          showBanner('Task reopened', 'success');
          const task = await API.getTask(currentId);
          const comments = await API.getComments(currentId).catch(() => []);
          const deps = await API.getDeps(currentId, 'both').catch(() => []);
          const cycles = await API.getDepCycles().catch(() => []);
          const container = document.getElementById('main-content').querySelector('#app-view');
          if (container) renderDetail(container, task, comments, deps, cycles);
        } catch (err) {
          reopenBtn.disabled = false;
          showBanner(err.message, 'error');
        }
      });
    }
  }

  function renderDetail(container, task, comments, rawDeps, cycles) {
    const labelsHtml = (task.labels || [])
      .map((l) => labelPillHtml(l, true))
      .join('');

    const hasCycles = Array.isArray(cycles) && cycles.length > 0;
    const cycleWarning = hasCycles
      ? `<div class="banner banner-warn" id="cycle-warning">
           ⚠ DEPENDENCY CYCLE DETECTED — the dependency graph has circular references.
         </div>`
      : '';

    const commentsHtml =
      comments.length === 0
        ? '<div class="empty-state" style="padding:16px;text-align:left">No comments yet.</div>'
        : comments
            .map(
              (c) => `
          <div class="comment-item">
            <div class="comment-header">
              <span class="comment-author">${escapeHtml(c.author || 'Unknown')}</span>
              ${c.created_at ? `<span class="comment-date">${escapeHtml(c.created_at)}</span>` : ''}
            </div>
            <div class="comment-body">${escapeHtml(c.body)}</div>
          </div>`
            )
            .join('');

    container.innerHTML = `
      <div>
        <div class="detail-back" onclick="history.back()">&#8592; Back</div>
        ${cycleWarning}

        <div class="detail-layout">
          <!-- Main column -->
          <div class="detail-main">
            <!-- Header -->
            <div>
              <div class="detail-meta-row" style="margin-bottom:8px">
                <span class="detail-id">${escapeHtml(task.id)}</span>
                ${statusPillHtml(task.status)}
                ${priorityHtml(task.priority)}
                <a href="#/graph/${encodeURIComponent(task.id)}" style="font-size:var(--font-size-sm);color:var(--nerv-dim-green);text-decoration:none;margin-left:.5rem">⬡ Graph</a>
              </div>
              <div class="detail-title" id="inline-title" title="Double-click to edit">${escapeHtml(task.title)}</div>
              ${renderActionButtons(task)}
            </div>

            <!-- Description -->
            ${task.description ? `
            <div class="detail-panel">
              <div class="detail-panel-title">Description</div>
              <div class="detail-description">${escapeHtml(task.description)}</div>
            </div>` : ''}

            <!-- Acceptance Criteria -->
            ${task.acceptance_criteria ? `
            <div class="detail-panel">
              <div class="detail-panel-title">Acceptance Criteria</div>
              <div class="detail-description">${escapeHtml(task.acceptance_criteria)}</div>
            </div>` : ''}

            <!-- Design -->
            ${task.design ? `
            <div class="detail-panel">
              <div class="detail-panel-title">Design</div>
              <div class="detail-description">${escapeHtml(task.design)}</div>
            </div>` : ''}

            <!-- Notes -->
            ${task.notes ? `
            <div class="detail-panel">
              <div class="detail-panel-title">Notes</div>
              <div class="detail-description">${escapeHtml(task.notes)}</div>
            </div>` : ''}

            <!-- Dependencies -->
            <div class="detail-panel" id="deps-panel">
              <div class="detail-panel-header">
                <div class="detail-panel-title">Dependencies</div>
                <button class="btn btn-sm" onclick="TaskDetailView.showAddDepModal()">+ Add</button>
              </div>
              <div class="dep-list" id="dep-list">${renderDepGroups(task.id, rawDeps)}</div>
            </div>

            <!-- Add-dep modal -->
            <div id="add-dep-modal" class="modal-overlay" style="display:none">
              <div class="modal-box">
                <div class="modal-title">ADD DEPENDENCY</div>
                <div class="form-field">
                  <label>Target Task ID</label>
                  <input id="dep-target-input" type="text" placeholder="e.g. bdview-ckk.1"
                    autocomplete="off"
                    oninput="TaskDetailView.onDepTargetInput(this.value)" />
                  <div id="dep-search-dropdown" class="autocomplete-list" style="display:none"></div>
                </div>
                <div class="form-field">
                  <label>Dependency Type</label>
                  <select id="dep-type-select">
                    <option value="blocks">blocks</option>
                    <option value="tracks">tracks</option>
                    <option value="related">related</option>
                    <option value="parent-child">parent-child</option>
                    <option value="caused-by">caused-by</option>
                    <option value="validates">validates</option>
                    <option value="supersedes">supersedes</option>
                  </select>
                </div>
                <div id="dep-modal-error" class="banner banner-error" style="display:none"></div>
                <div class="modal-actions">
                  <button class="btn" id="dep-submit-btn" onclick="TaskDetailView.submitAddDep()">ADD</button>
                  <button class="btn btn-ghost" onclick="TaskDetailView.hideAddDepModal()">CANCEL</button>
                </div>
              </div>
            </div>

            <!-- Comments -->
            <div class="detail-panel" id="comments-panel">
              <div class="detail-panel-title">Comments (${comments.length})</div>
              <div class="comment-list" id="comment-list">${commentsHtml}</div>
              <div class="add-comment-form" id="add-comment-form">
                <textarea id="comment-input" placeholder="Add a comment..."></textarea>
                <div>
                  <button class="btn btn-sm" onclick="TaskDetailView.submitComment()">Post Comment</button>
                </div>
              </div>
            </div>
          </div>

          <!-- Sidebar -->
          <div class="detail-sidebar">
            <div class="detail-panel">
              <div class="detail-panel-title">Details</div>
              <div class="detail-field">
                <span class="detail-field-key">Status</span>
                <span class="detail-field-val" id="inline-status-wrap">${statusPillHtml(task.status)}</span>
              </div>
              <div class="detail-field">
                <span class="detail-field-key">Type</span>
                <span class="detail-field-val" id="inline-type">${escapeHtml(task.issue_type || '-')}</span>
              </div>
              <div class="detail-field">
                <span class="detail-field-key">Priority</span>
                <span class="detail-field-val" id="inline-priority">${priorityHtml(task.priority)}</span>
              </div>
              <div class="detail-field">
                <span class="detail-field-key">Owner</span>
                <span class="detail-field-val" id="inline-owner" style="color:var(--nerv-amber)" title="Double-click to edit">${escapeHtml(task.owner || '-')}</span>
              </div>
              ${task.parent ? `
              <div class="detail-field">
                <span class="detail-field-key">Parent</span>
                <span class="detail-field-val">
                  <a href="/#/tasks/${encodeURIComponent(task.parent)}">${escapeHtml(task.parent)}</a>
                </span>
              </div>` : ''}
            </div>

            <!-- Labels -->
            <div class="detail-panel" id="labels-panel">
              <div class="detail-panel-title">Labels</div>
              <div class="labels-list" id="labels-list">
                ${labelsHtml || '<span style="color:var(--text-muted);font-size:12px">None</span>'}
              </div>
              <div class="add-label-container" id="add-label-container">
                <button class="add-label-btn" id="add-label-btn" onclick="TaskDetailView.showLabelAutocomplete()">+ Add Label</button>
                <div class="label-autocomplete" id="label-autocomplete">
                  <input
                    type="text"
                    class="label-autocomplete-input"
                    id="label-autocomplete-input"
                    placeholder="Filter labels..."
                    oninput="TaskDetailView.filterLabelSuggestions(this.value)"
                  />
                  <div class="label-autocomplete-list" id="label-autocomplete-list"></div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>`;

    // Close autocomplete on outside click
    document.addEventListener('click', onOutsideClick);

    // ── Attach inline edit handlers ───────────────────────────────────────────
    attachActionHandlers(task);

    // Title: double-click to edit
    const titleEl = document.getElementById('inline-title');
    if (titleEl) makeEditableText(titleEl, 'title');

    // Owner (assignee): double-click to edit
    const ownerEl = document.getElementById('inline-owner');
    if (ownerEl) makeEditableText(ownerEl, 'assignee');

    // Status: replace with select
    const statusWrap = document.getElementById('inline-status-wrap');
    if (statusWrap) {
      const sel = document.createElement('select');
      sel.className = 'filter-select';
      sel.id = 'inline-status';
      sel.style.fontSize = 'var(--font-size-sm)';
      STATUSES.forEach(s => {
        const o = document.createElement('option');
        o.value = s;
        o.textContent = s;
        if (s === task.status) o.selected = true;
        sel.appendChild(o);
      });
      sel.onchange = async () => {
        try { await patchField('status', sel.value, sel); }
        catch (_) { sel.value = task.status; }
      };
      statusWrap.replaceWith(sel);
    }

    // Type: replace with select
    const typeEl = document.getElementById('inline-type');
    if (typeEl) makeSelectField(typeEl, 'type', ISSUE_TYPES);

    // Priority: replace with select
    const prioEl = document.getElementById('inline-priority');
    if (prioEl) {
      const sel = document.createElement('select');
      sel.className = 'filter-select';
      sel.style.fontSize = 'var(--font-size-sm)';
      [0,1,2,3,4].forEach(p => {
        const o = document.createElement('option');
        o.value = p;
        o.textContent = `P${p}`;
        if (p === task.priority) o.selected = true;
        sel.appendChild(o);
      });
      sel.onchange = async () => {
        try { await patchField('priority', Number(sel.value), sel); }
        catch (_) { sel.value = task.priority; }
      };
      prioEl.replaceWith(sel);
    }
  }

  function onOutsideClick(e) {
    const ac = document.getElementById('label-autocomplete');
    const btn = document.getElementById('add-label-btn');
    if (ac && btn && !ac.contains(e.target) && e.target !== btn) {
      hideLabelAutocomplete();
    }
  }

  function showLabelAutocomplete() {
    const ac = document.getElementById('label-autocomplete');
    const input = document.getElementById('label-autocomplete-input');
    if (!ac) return;
    ac.classList.add('visible');
    filterLabelSuggestions('');
    input && input.focus();
  }

  function hideLabelAutocomplete() {
    const ac = document.getElementById('label-autocomplete');
    if (ac) ac.classList.remove('visible');
  }

  function filterLabelSuggestions(q) {
    const list = document.getElementById('label-autocomplete-list');
    if (!list) return;
    const filtered = allLabels.filter((l) =>
      l.toLowerCase().includes(q.toLowerCase())
    );
    if (filtered.length === 0) {
      list.innerHTML = '<div class="label-autocomplete-item" style="color:var(--text-muted)">No labels found</div>';
      return;
    }
    list.innerHTML = filtered
      .slice(0, 20)
      .map(
        (l) =>
          `<div class="label-autocomplete-item" onclick="TaskDetailView.addLabel('${escapeHtml(l).replace(/'/g, "\\'")}')">
             ${TaskListView.labelPillHtml(l, false)} ${escapeHtml(l)}
           </div>`
      )
      .join('');
  }

  async function addLabel(label) {
    hideLabelAutocomplete();
    try {
      await API.addLabel(currentId, label);
      refreshLabels();
    } catch (err) {
      showBanner(err.message, 'error');
    }
  }

  async function removeLabel(label) {
    try {
      await API.removeLabel(currentId, label);
      refreshLabels();
    } catch (err) {
      showBanner(err.message, 'error');
    }
  }

  async function refreshLabels() {
    try {
      const task = await API.getTask(currentId);
      const list = document.getElementById('labels-list');
      if (!list) return;
      const html = (task.labels || [])
        .map((l) => labelPillHtml(l, true))
        .join('');
      list.innerHTML = html || '<span style="color:var(--text-muted);font-size:12px">None</span>';
    } catch (_) {}
  }

  async function submitComment() {
    const input = document.getElementById('comment-input');
    if (!input) return;
    const body = input.value.trim();
    if (!body) return;

    input.disabled = true;
    try {
      await API.addComment(currentId, body);
      input.value = '';
      // Refresh comments
      const comments = await API.getComments(currentId);
      const list = document.getElementById('comment-list');
      if (list) {
        list.innerHTML = comments
          .map(
            (c) => `
          <div class="comment-item">
            <div class="comment-header">
              <span class="comment-author">${escapeHtml(c.author || 'Unknown')}</span>
              ${c.created_at ? `<span class="comment-date">${escapeHtml(c.created_at)}</span>` : ''}
            </div>
            <div class="comment-body">${escapeHtml(c.body)}</div>
          </div>`
          )
          .join('');
      }
      // Update panel title
      const panel = document.getElementById('comments-panel');
      if (panel) {
        const title = panel.querySelector('.detail-panel-title');
        if (title) title.textContent = `Comments (${comments.length})`;
      }
    } catch (err) {
      showBanner(err.message, 'error');
    } finally {
      input.disabled = false;
    }
  }

  function showBanner(msg, type) {
    const existing = document.getElementById('detail-banner');
    if (existing) existing.remove();
    const div = document.createElement('div');
    div.id = 'detail-banner';
    div.className = `banner banner-${type}`;
    div.textContent = msg;
    const container = document.getElementById('main-content');
    if (container) container.prepend(div);
    setTimeout(() => div.remove(), 4000);
  }

  // ── Dep management ───────────────────────────────────────────────────────────

  async function refreshDeps() {
    try {
      const [deps, cycles] = await Promise.all([
        API.getDeps(currentId, 'both').catch(() => []),
        API.getDepCycles().catch(() => []),
      ]);
      const list = document.getElementById('dep-list');
      if (list) list.innerHTML = renderDepGroups(currentId, deps);
      // Refresh cycle warning
      const existing = document.getElementById('cycle-warning');
      const hasCycles = Array.isArray(cycles) && cycles.length > 0;
      if (hasCycles && !existing) {
        const warn = document.createElement('div');
        warn.id = 'cycle-warning';
        warn.className = 'banner banner-warn';
        warn.textContent = '⚠ DEPENDENCY CYCLE DETECTED — the dependency graph has circular references.';
        const back = document.querySelector('.detail-back');
        if (back && back.parentNode) back.parentNode.insertBefore(warn, back.nextSibling);
      } else if (!hasCycles && existing) {
        existing.remove();
      }
    } catch (_) {}
  }

  async function removeDep(taskId, depId) {
    if (!confirm(`Remove dependency on ${depId}?`)) return;
    try {
      await API.removeDep(taskId, depId);
      await refreshDeps();
    } catch (err) {
      showBanner(err.message, 'error');
    }
  }

  function showAddDepModal() {
    const modal = document.getElementById('add-dep-modal');
    if (!modal) return;
    modal.style.display = 'flex';
    const input = document.getElementById('dep-target-input');
    if (input) { input.value = ''; input.focus(); }
    const dropdown = document.getElementById('dep-search-dropdown');
    if (dropdown) dropdown.style.display = 'none';
    const err = document.getElementById('dep-modal-error');
    if (err) err.style.display = 'none';
  }

  function hideAddDepModal() {
    const modal = document.getElementById('add-dep-modal');
    if (modal) modal.style.display = 'none';
    if (depSearchTimer) { clearTimeout(depSearchTimer); depSearchTimer = null; }
  }

  function onDepTargetInput(q) {
    const dropdown = document.getElementById('dep-search-dropdown');
    if (!dropdown) return;
    if (depSearchTimer) clearTimeout(depSearchTimer);
    if (!q.trim()) { dropdown.style.display = 'none'; return; }
    depSearchTimer = setTimeout(async () => {
      try {
        const results = await API.search(q);
        if (!results || results.length === 0) { dropdown.style.display = 'none'; return; }
        dropdown.innerHTML = results.slice(0, 10).map((t) =>
          `<div class="autocomplete-item" onclick="TaskDetailView.selectDepTarget(${JSON.stringify(t.id)})">
             <span class="dep-id">${escapeHtml(t.id)}</span>
             <span style="color:var(--text-muted)">${escapeHtml(t.title)}</span>
           </div>`
        ).join('');
        dropdown.style.display = 'block';
      } catch (_) { dropdown.style.display = 'none'; }
    }, 200);
  }

  function selectDepTarget(id) {
    const input = document.getElementById('dep-target-input');
    if (input) input.value = id;
    const dropdown = document.getElementById('dep-search-dropdown');
    if (dropdown) dropdown.style.display = 'none';
  }

  async function submitAddDep() {
    const targetInput = document.getElementById('dep-target-input');
    const typeSelect = document.getElementById('dep-type-select');
    const errEl = document.getElementById('dep-modal-error');
    const submitBtn = document.getElementById('dep-submit-btn');
    if (!targetInput || !typeSelect) return;

    const targetId = targetInput.value.trim();
    const depType = typeSelect.value;

    if (!targetId) {
      if (errEl) { errEl.textContent = 'Target task ID is required'; errEl.style.display = 'block'; }
      return;
    }

    submitBtn.disabled = true;
    try {
      await API.addDep(currentId, targetId, depType);
      hideAddDepModal();
      await refreshDeps();
    } catch (err) {
      if (errEl) { errEl.textContent = err.message; errEl.style.display = 'block'; }
    } finally {
      submitBtn.disabled = false;
    }
  }

  // Close modal on outside click
  document.addEventListener('click', (e) => {
    const modal = document.getElementById('add-dep-modal');
    if (modal && modal.style.display !== 'none') {
      const box = modal.querySelector('.modal-box');
      if (box && !box.contains(e.target)) hideAddDepModal();
    }
  });

  // Close autocomplete dropdown on outside click
  document.addEventListener('click', (e) => {
    const dropdown = document.getElementById('dep-search-dropdown');
    const input = document.getElementById('dep-target-input');
    if (dropdown && input && !input.contains(e.target) && !dropdown.contains(e.target)) {
      dropdown.style.display = 'none';
    }
  });

  return {
    render,
    removeLabel,
    addLabel,
    showLabelAutocomplete,
    filterLabelSuggestions,
    submitComment,
    removeDep,
    showAddDepModal,
    hideAddDepModal,
    onDepTargetInput,
    selectDepTarget,
    submitAddDep,
  };
})();
