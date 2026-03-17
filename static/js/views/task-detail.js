/**
 * Task detail view (/#/tasks/:id)
 * Shows full metadata with inline editing, action buttons, labels, comments.
 */
const TaskDetailView = (() => {
  let currentId = null;
  let allLabels = [];
  let depSearchTimer = null;
  let saveFlight = 0;
  let taskData = null;
  let titleEditActive = false;
  let assigneeOrig = '';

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

  // ── Flight management (disable controls during save) ─────────────────────────

  function setFlight(delta) {
    saveFlight = Math.max(0, saveFlight + delta);
    const inFlight = saveFlight > 0;
    const actionsEl = document.getElementById('action-buttons');
    if (actionsEl) actionsEl.classList.toggle('saving', inFlight);
    document.querySelectorAll('.inline-select, .inline-input').forEach((el) => {
      el.disabled = inFlight;
    });
  }

  // ── Toast notifications ───────────────────────────────────────────────────────

  function showToast(msg, type) {
    let toast = document.getElementById('detail-toast');
    if (!toast) {
      toast = document.createElement('div');
      toast.id = 'detail-toast';
      document.body.appendChild(toast);
    }
    toast.textContent = msg;
    toast.className = `toast toast-${type || 'info'}`;
    void toast.offsetWidth;
    toast.classList.add('visible');
    clearTimeout(toast._timer);
    toast._timer = setTimeout(() => toast.classList.remove('visible'), 3000);
  }

  // ── Flash animations ──────────────────────────────────────────────────────────

  function flashEl(el, ok) {
    if (!el) return;
    el.classList.remove('flash-success', 'flash-error');
    void el.offsetWidth;
    el.classList.add(ok ? 'flash-success' : 'flash-error');
    el.addEventListener('animationend', () => {
      el.classList.remove('flash-success', 'flash-error');
    }, { once: true });
  }

  // ── Generic field save ────────────────────────────────────────────────────────

  async function saveField(field, value) {
    if (!currentId || !taskData) return;
    const oldValue = taskData[field];
    if (value === oldValue) return;

    taskData[field] = value;
    setFlight(1);
    try {
      // PATCH body uses 'type' not 'issue_type'
      const apiField = field === 'issue_type' ? 'type' : field;
      await API.updateTask(currentId, { [apiField]: value });
      const el = document.getElementById(`field-${field}`);
      flashEl(el, true);
      showToast('Saved', 'success');
    } catch (err) {
      taskData[field] = oldValue;
      const el = document.getElementById(`field-${field}`);
      if (el) {
        if (el.tagName === 'SELECT') el.value = String(oldValue ?? '');
        else if (el.tagName === 'INPUT') el.value = String(oldValue ?? '');
        flashEl(el, false);
      }
      showToast(err.message, 'error');
    } finally {
      setFlight(-1);
    }
  }

  // ── Title inline editing ──────────────────────────────────────────────────────

  function startEditTitle() {
    if (saveFlight > 0 || titleEditActive) return;
    const el = document.getElementById('title-el');
    if (!el) return;
    titleEditActive = true;
    el.contentEditable = 'true';
    el.focus();
    const range = document.createRange();
    range.selectNodeContents(el);
    const sel = window.getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
  }

  async function stopEditTitle(save) {
    if (!titleEditActive) return;
    titleEditActive = false;
    const el = document.getElementById('title-el');
    if (!el) return;
    el.contentEditable = 'false';

    if (!save) {
      el.textContent = taskData ? taskData.title : '';
      return;
    }

    const newTitle = el.textContent.trim();
    if (!newTitle || !taskData || newTitle === taskData.title) return;

    const oldTitle = taskData.title;
    taskData.title = newTitle;
    setFlight(1);
    try {
      await API.updateTask(currentId, { title: newTitle });
      flashEl(el, true);
      showToast('Title saved', 'success');
    } catch (err) {
      taskData.title = oldTitle;
      el.textContent = oldTitle;
      flashEl(el, false);
      showToast(err.message, 'error');
    } finally {
      setFlight(-1);
    }
  }

  function onTitleKeydown(e) {
    if (e.key === 'Enter') { e.preventDefault(); stopEditTitle(true); }
    else if (e.key === 'Escape') { e.preventDefault(); stopEditTitle(false); }
  }

  function onTitleBlur() {
    if (titleEditActive) stopEditTitle(true);
  }

  // ── Assignee field ────────────────────────────────────────────────────────────

  function onAssigneeFocus(el) {
    assigneeOrig = el.value;
  }

  async function onAssigneeBlur(el) {
    const newVal = el.value.trim();
    if (newVal === assigneeOrig) return;
    const oldVal = assigneeOrig;
    if (taskData) taskData.assignee = newVal;
    setFlight(1);
    try {
      await API.updateTask(currentId, { assignee: newVal });
      flashEl(el, true);
      showToast('Assignee saved', 'success');
    } catch (err) {
      if (taskData) taskData.assignee = oldVal;
      el.value = oldVal;
      flashEl(el, false);
      showToast(err.message, 'error');
    } finally {
      setFlight(-1);
    }
  }

  function onAssigneeKeydown(e) {
    if (e.key === 'Enter') { e.preventDefault(); e.target.blur(); }
    else if (e.key === 'Escape') {
      e.preventDefault();
      e.target.value = assigneeOrig;
      e.target.blur();
    }
  }

  // ── Description overlay ───────────────────────────────────────────────────────

  function showDescEdit() {
    const overlay = document.getElementById('desc-overlay');
    if (!overlay) return;
    const ta = document.getElementById('desc-edit-ta');
    if (ta) ta.value = taskData ? (taskData.description || '') : '';
    overlay.style.display = 'flex';
    if (ta) ta.focus();
  }

  function hideDescEdit() {
    const overlay = document.getElementById('desc-overlay');
    if (overlay) overlay.style.display = 'none';
  }

  async function saveDescription() {
    const ta = document.getElementById('desc-edit-ta');
    const newDesc = ta ? ta.value : '';
    const oldDesc = taskData ? (taskData.description || '') : '';
    if (newDesc === oldDesc) { hideDescEdit(); return; }

    hideDescEdit();
    if (taskData) taskData.description = newDesc;

    const descEl = document.getElementById('description-content');
    if (descEl) descEl.textContent = newDesc;

    setFlight(1);
    try {
      await API.updateTask(currentId, { description: newDesc });
      const panel = document.getElementById('description-panel');
      flashEl(panel, true);
      showToast('Description saved', 'success');
    } catch (err) {
      if (taskData) taskData.description = oldDesc;
      const descEl2 = document.getElementById('description-content');
      if (descEl2) descEl2.textContent = oldDesc;
      showToast(err.message, 'error');
    } finally {
      setFlight(-1);
    }
  }

  // ── Action buttons ────────────────────────────────────────────────────────────

  let triageSuggestion = null;

  function renderActionButtons(task) {
    const isClosed = task.status === 'closed';
    if (isClosed) {
      return `<button class="btn btn-sm btn-reopen" onclick="TaskDetailView.reopenTask()" title="Reopen task">REOPEN</button>`;
    }
    const claimDisabled = task.owner ? 'disabled' : '';
    const claimTitle = task.owner ? `Owned by ${escapeHtml(task.owner)}` : 'Claim this task';
    let html = `
      <button class="btn btn-sm btn-claim" onclick="TaskDetailView.claimTask()" ${claimDisabled} title="${claimTitle}">CLAIM</button>
      <button class="btn btn-sm btn-danger" onclick="TaskDetailView.showCloseModal()" title="Close task">CLOSE</button>`;

    // Add triage action buttons if a suggestion exists for this task
    if (triageSuggestion) {
      const actionColors = {
        close: 'var(--nerv-red)', defer: 'var(--nerv-amber)', reassign: 'var(--nerv-dim-green)',
      };
      const actionLabels = { close: 'CLOSE (TRIAGE)', defer: 'DEFER', reassign: 'REASSIGN' };
      const color = actionColors[triageSuggestion.action] || 'var(--nerv-amber)';
      const label = actionLabels[triageSuggestion.action] || triageSuggestion.action.toUpperCase();
      html += `
        <button class="btn btn-sm" onclick="TaskDetailView.applyTriageAction()"
          title="${escapeHtml(triageSuggestion.reason)}"
          style="border-color:${color};color:${color}">${label}</button>`;
    }
    return html;
  }

  async function claimTask() {
    if (!currentId || saveFlight > 0) return;
    setFlight(1);
    try {
      await API.claimTask(currentId);
      taskData = await API.getTask(currentId);
      refreshTaskActions(taskData);
      showToast('Task claimed', 'success');
    } catch (err) {
      showToast(err.message, 'error');
    } finally {
      setFlight(-1);
    }
  }

  function showCloseModal() {
    const modal = document.getElementById('close-modal');
    if (!modal) return;
    modal.style.display = 'flex';
    const ta = document.getElementById('close-reason-input');
    if (ta) { ta.value = ''; ta.focus(); }
  }

  function hideCloseModal() {
    const modal = document.getElementById('close-modal');
    if (modal) modal.style.display = 'none';
  }

  async function submitClose() {
    if (!currentId || saveFlight > 0) return;
    const ta = document.getElementById('close-reason-input');
    const reason = ta ? ta.value.trim() : '';
    hideCloseModal();
    setFlight(1);
    try {
      await API.closeTask(currentId, reason || undefined);
      taskData = await API.getTask(currentId);
      refreshTaskActions(taskData);
      showToast('Task closed', 'success');
    } catch (err) {
      showToast(err.message, 'error');
    } finally {
      setFlight(-1);
    }
  }

  async function reopenTask() {
    if (!currentId || saveFlight > 0) return;
    setFlight(1);
    try {
      await API.reopenTask(currentId);
      taskData = await API.getTask(currentId);
      refreshTaskActions(taskData);
      showToast('Task reopened', 'success');
    } catch (err) {
      showToast(err.message, 'error');
    } finally {
      setFlight(-1);
    }
  }

  async function applyTriageAction() {
    if (!currentId || saveFlight > 0 || !triageSuggestion) return;
    setFlight(1);
    try {
      if (triageSuggestion.action === 'close') {
        await API.closeTask(currentId, 'Triaged: closed as stale');
      } else if (triageSuggestion.action === 'defer') {
        const curPrio = taskData ? (taskData.priority ?? 2) : 2;
        const newPrio = Math.min(curPrio + 1, 4);
        await API.updateTask(currentId, { priority: newPrio, status: 'deferred' });
      } else if (triageSuggestion.action === 'reassign') {
        await API.updateTask(currentId, { assignee: '' });
      }
      triageSuggestion = null;
      taskData = await API.getTask(currentId);
      refreshTaskActions(taskData);
      showToast('Triage action applied', 'success');
    } catch (err) {
      showToast(err.message, 'error');
    } finally {
      setFlight(-1);
    }
  }

  function refreshTaskActions(task) {
    const actionsEl = document.getElementById('action-buttons');
    if (actionsEl) actionsEl.innerHTML = renderActionButtons(task);

    const statusDisplay = document.getElementById('status-display');
    if (statusDisplay) statusDisplay.innerHTML = statusPillHtml(task.status);

    const statusSelect = document.getElementById('field-status');
    if (statusSelect) statusSelect.value = task.status || 'open';

    const ownerDisplay = document.getElementById('field-owner-display');
    if (ownerDisplay) ownerDisplay.textContent = task.owner || '-';
  }

  // ── Render ────────────────────────────────────────────────────────────────────

  async function render(container, id) {
    currentId = id;
    taskData = null;
    titleEditActive = false;
    container.innerHTML = `
      <div>
        <div class="detail-back" onclick="history.back()">&#8592; Back</div>
        <div class="loading-state" id="detail-loading">[ LOADING... ]</div>
      </div>`;

    try {
      const [task, comments, deps, cycles, triageAll] = await Promise.all([
        API.getTask(id),
        API.getComments(id).catch(() => []),
        API.getDeps(id, 'both').catch(() => []),
        API.getDepCycles().catch(() => []),
        API.getTriageSuggestions().catch(() => []),
      ]);
      allLabels = await API.getLabels().catch(() => []);
      taskData = task;
      triageSuggestion = (triageAll || []).find(s => s.task_id === id) || null;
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

    const triageBanner = triageSuggestion
      ? `<div class="banner" style="background:rgba(255,107,0,0.1);border:1px solid var(--nerv-amber);color:var(--nerv-amber);padding:8px 12px;margin-bottom:8px;font-size:var(--font-size-sm)">
           ⚠ NEEDS TRIAGE — ${escapeHtml(triageSuggestion.reason)} (${triageSuggestion.staleness_days}d stale)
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

    const statusOptions = ['open','in_progress','blocked','ready','closed']
      .map((s) => `<option value="${s}"${task.status === s ? ' selected' : ''}>${s}</option>`)
      .join('');

    const priorityOptions = [0,1,2,3,4]
      .map((p) => `<option value="${p}"${task.priority === p ? ' selected' : ''}>P${p}</option>`)
      .join('');

    const typeOptions = ['task','bug','epic','story','chore','spike']
      .map((t) => `<option value="${t}"${task.issue_type === t ? ' selected' : ''}>${t}</option>`)
      .join('');

    container.innerHTML = `
      <div>
        <div class="detail-back" onclick="history.back()">&#8592; Back</div>
        ${cycleWarning}
        ${triageBanner}

        <div class="detail-layout">
          <!-- Main column -->
          <div class="detail-main">
            <!-- Header: id + status + priority + actions + title -->
            <div>
              <div class="detail-meta-row" style="margin-bottom:8px">
                <span class="detail-id">${escapeHtml(task.id)}</span>
                <span id="status-display">${statusPillHtml(task.status)}</span>
                ${priorityHtml(task.priority)}
                <a href="#/graph/${encodeURIComponent(task.id)}" style="font-size:var(--font-size-sm);color:var(--nerv-dim-green);text-decoration:none;margin-left:.5rem">⬡ Graph</a>
                <div class="action-buttons" id="action-buttons">${renderActionButtons(task)}</div>
              </div>
              <div class="detail-title editable-title" id="title-el"
                tabindex="0"
                onclick="TaskDetailView.startEditTitle()"
                onkeydown="TaskDetailView.onTitleKeydown(event)"
                onblur="TaskDetailView.onTitleBlur()"
                title="Click to edit title"
              >${escapeHtml(task.title)}</div>
            </div>

            <!-- Description -->
            <div class="detail-panel" id="description-panel">
              <div class="detail-panel-header">
                <div class="detail-panel-title">Description</div>
                <button class="btn-edit-icon" title="Edit description" onclick="TaskDetailView.showDescEdit()">✎</button>
              </div>
              <div class="detail-description" id="description-content">${task.description ? escapeHtml(task.description) : '<span style="color:var(--text-muted);font-size:12px">No description. Click ✎ to add one.</span>'}</div>
            </div>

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
                  <input id="dep-target-input" type="text" placeholder="e.g. ramiel-ckk.1"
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

            <!-- Close reason modal -->
            <div id="close-modal" class="modal-overlay" style="display:none">
              <div class="modal-box">
                <div class="modal-title">CLOSE TASK</div>
                <div class="form-field">
                  <label>Reason (optional)</label>
                  <textarea id="close-reason-input" placeholder="Why is this being closed?" rows="3"
                    style="width:100%;background:var(--bg);border:1px solid var(--border);color:var(--nerv-white);font-family:inherit;font-size:13px;padding:8px;resize:vertical;outline:none;border-radius:2px;"></textarea>
                </div>
                <div class="modal-actions">
                  <button class="btn btn-danger" onclick="TaskDetailView.submitClose()">CLOSE TASK</button>
                  <button class="btn btn-ghost" onclick="TaskDetailView.hideCloseModal()">CANCEL</button>
                </div>
              </div>
            </div>

            <!-- Description edit overlay -->
            <div id="desc-overlay" class="modal-overlay" style="display:none">
              <div class="modal-box" style="min-width:600px;max-width:800px;width:90%">
                <div class="modal-title">EDIT DESCRIPTION</div>
                <textarea id="desc-edit-ta" rows="12"
                  style="width:100%;background:var(--bg);border:1px solid var(--border);color:var(--nerv-white);font-family:inherit;font-size:13px;padding:8px;resize:vertical;outline:none;min-height:200px;border-radius:2px;"></textarea>
                <div class="modal-actions">
                  <button class="btn" onclick="TaskDetailView.saveDescription()">SAVE</button>
                  <button class="btn btn-ghost" onclick="TaskDetailView.hideDescEdit()">CANCEL</button>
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
            <div class="detail-panel" id="sidebar-details">
              <div class="detail-panel-title">Details</div>
              <div class="detail-field">
                <span class="detail-field-key">Status</span>
                <span class="detail-field-val">
                  <select class="inline-select" id="field-status"
                    onchange="TaskDetailView.saveField('status', this.value)">
                    ${statusOptions}
                  </select>
                </span>
              </div>
              <div class="detail-field">
                <span class="detail-field-key">Priority</span>
                <span class="detail-field-val">
                  <select class="inline-select" id="field-priority"
                    onchange="TaskDetailView.saveField('priority', parseInt(this.value))">
                    ${priorityOptions}
                  </select>
                </span>
              </div>
              <div class="detail-field">
                <span class="detail-field-key">Type</span>
                <span class="detail-field-val">
                  <select class="inline-select" id="field-issue_type"
                    onchange="TaskDetailView.saveField('issue_type', this.value)">
                    ${typeOptions}
                  </select>
                </span>
              </div>
              <div class="detail-field">
                <span class="detail-field-key">Owner</span>
                <span class="detail-field-val" id="field-owner-display" style="color:var(--nerv-amber)">${escapeHtml(task.owner || '-')}</span>
              </div>
              <div class="detail-field">
                <span class="detail-field-key">Assignee</span>
                <span class="detail-field-val">
                  <input class="inline-input" id="field-assignee" type="text"
                    value="${escapeHtml(task.assignee || task.owner || '')}"
                    placeholder="-"
                    onkeydown="TaskDetailView.onAssigneeKeydown(event)"
                    onfocus="TaskDetailView.onAssigneeFocus(this)"
                    onblur="TaskDetailView.onAssigneeBlur(this)" />
                </span>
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
      showToast(err.message, 'error');
    }
  }

  async function removeLabel(label) {
    try {
      await API.removeLabel(currentId, label);
      refreshLabels();
    } catch (err) {
      showToast(err.message, 'error');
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
      const panel = document.getElementById('comments-panel');
      if (panel) {
        const title = panel.querySelector('.detail-panel-title');
        if (title) title.textContent = `Comments (${comments.length})`;
      }
    } catch (err) {
      showToast(err.message, 'error');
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
      showToast(err.message, 'error');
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

  // Close modals on outside click
  document.addEventListener('click', (e) => {
    const modal = document.getElementById('add-dep-modal');
    if (modal && modal.style.display !== 'none') {
      const box = modal.querySelector('.modal-box');
      if (box && !box.contains(e.target)) hideAddDepModal();
    }
    const closeModal = document.getElementById('close-modal');
    if (closeModal && closeModal.style.display !== 'none') {
      const box = closeModal.querySelector('.modal-box');
      if (box && !box.contains(e.target)) hideCloseModal();
    }
    const descOverlay = document.getElementById('desc-overlay');
    if (descOverlay && descOverlay.style.display !== 'none') {
      const box = descOverlay.querySelector('.modal-box');
      if (box && !box.contains(e.target)) hideDescEdit();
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
    // Labels
    removeLabel,
    addLabel,
    showLabelAutocomplete,
    filterLabelSuggestions,
    // Comments
    submitComment,
    // Deps
    removeDep,
    showAddDepModal,
    hideAddDepModal,
    onDepTargetInput,
    selectDepTarget,
    submitAddDep,
    // Inline field editing
    saveField,
    startEditTitle,
    onTitleKeydown,
    onTitleBlur,
    onAssigneeFocus,
    onAssigneeBlur,
    onAssigneeKeydown,
    showDescEdit,
    hideDescEdit,
    saveDescription,
    // Action buttons
    claimTask,
    showCloseModal,
    hideCloseModal,
    submitClose,
    reopenTask,
    applyTriageAction,
  };
})();
