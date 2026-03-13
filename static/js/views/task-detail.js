/**
 * Task detail view (/#/tasks/:id)
 * Shows full metadata, labels (with remove + add w/ autocomplete), comments.
 */
const TaskDetailView = (() => {
  let currentId = null;
  let allLabels = [];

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
      const [task, comments] = await Promise.all([
        API.getTask(id),
        API.getComments(id).catch(() => []),
      ]);
      allLabels = await API.getLabels().catch(() => []);
      renderDetail(container, task, comments);
    } catch (err) {
      container.innerHTML = `<div class="banner banner-error">${escapeHtml(err.message)}</div>`;
    }
  }

  function renderDetail(container, task, comments) {
    const deps = task.dependencies || [];
    const parents = deps.filter((d) => d.dependency_type === 'parent-child');
    const blockers = deps.filter((d) => d.dependency_type === 'blocks');

    const labelsHtml = (task.labels || [])
      .map((l) => labelPillHtml(l, true))
      .join('');

    const depsHtml =
      deps.length === 0
        ? '<span style="color:var(--text-muted);font-size:12px">None</span>'
        : deps
            .map(
              (d) => `
          <div class="dep-item">
            <span class="dep-type">${escapeHtml(d.dependency_type)}</span>
            <a class="dep-id" href="/#/tasks/${encodeURIComponent(d.id)}">${escapeHtml(d.id)}</a>
            <span class="dep-title">${escapeHtml(d.title || '')}</span>
            ${d.status ? statusPillHtml(d.status) : ''}
          </div>`
            )
            .join('');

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

        <div class="detail-layout">
          <!-- Main column -->
          <div class="detail-main">
            <!-- Header -->
            <div>
              <div class="detail-meta-row" style="margin-bottom:8px">
                <span class="detail-id">${escapeHtml(task.id)}</span>
                ${statusPillHtml(task.status)}
                ${priorityHtml(task.priority)}
              </div>
              <div class="detail-title">${escapeHtml(task.title)}</div>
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
            <div class="detail-panel">
              <div class="detail-panel-title">Dependencies</div>
              <div class="dep-list">${depsHtml}</div>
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
                <span class="detail-field-key">Type</span>
                <span class="detail-field-val">${escapeHtml(task.issue_type || '-')}</span>
              </div>
              <div class="detail-field">
                <span class="detail-field-key">Owner</span>
                <span class="detail-field-val" style="color:var(--nerv-amber)">${escapeHtml(task.owner || '-')}</span>
              </div>
              <div class="detail-field">
                <span class="detail-field-key">Priority</span>
                <span class="detail-field-val">${priorityHtml(task.priority)}</span>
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

  return {
    render,
    removeLabel,
    addLabel,
    showLabelAutocomplete,
    filterLabelSuggestions,
    submitComment,
  };
})();
