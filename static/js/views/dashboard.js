/** Dashboard view — aggregate stats + charts (bdview-ckk.11) */

const DashboardView = (() => {
    const STATUS_COLORS = {
        open:        'var(--nerv-dim-green)',
        in_progress: 'var(--nerv-amber)',
        blocked:     'var(--nerv-red)',
        closed:      'var(--nerv-purple)',
        deferred:    '#888',
    };
    const STATUS_ICONS = {
        open: '◇', in_progress: '◆', blocked: '▬', closed: '■', deferred: '○',
    };
    const PRIORITY_COLORS = [
        '#FF2020', '#FF6B00', '#FFB800', '#1A5C0A', '#444',
    ];

    function esc(s) {
        return String(s || '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
    }

    function relTime(iso) {
        if (!iso) return '';
        const diff = Date.now() - new Date(iso).getTime();
        const s = Math.floor(diff / 1000);
        if (s < 60)   return `${s}s ago`;
        if (s < 3600) return `${Math.floor(s/60)}m ago`;
        if (s < 86400) return `${Math.floor(s/3600)}h ago`;
        return `${Math.floor(s/86400)}d ago`;
    }

    function barChart(data, colors, maxVal, linkPrefix) {
        if (!data || data.length === 0) return '<div class="empty-state">No data</div>';
        return data.map(([label, count]) => {
            const pct = maxVal > 0 ? (count / maxVal * 100) : 0;
            const color = colors[label] || 'var(--nerv-dim-green)';
            const href  = linkPrefix ? `${linkPrefix}${encodeURIComponent(label)}` : null;
            const inner = `
                <div style="display:flex;align-items:center;gap:.5rem;margin-bottom:.3rem">
                    <div style="width:7rem;color:var(--nerv-dim-green);font-size:var(--font-size-sm);text-align:right;flex-shrink:0">${esc(label)}</div>
                    <div style="flex:1;background:var(--bg-card);height:1rem;position:relative">
                        <div style="width:${pct.toFixed(1)}%;background:${color};height:100%;transition:width .3s"></div>
                    </div>
                    <div style="width:3rem;color:var(--nerv-white);font-size:var(--font-size-sm);text-align:right">${count}</div>
                </div>
            `;
            return href
                ? `<a href="#${href}" style="display:block;text-decoration:none">${inner}</a>`
                : inner;
        }).join('');
    }

    function renderStats(stats) {
        const keys = ['open','in_progress','blocked','closed','deferred'];
        const cards = keys.map(k => {
            const count = stats[k] ?? 0;
            const icon  = STATUS_ICONS[k] || '?';
            const color = STATUS_COLORS[k] || 'var(--nerv-dim-green)';
            const label = k.replace('_', ' ').toUpperCase();
            return `
                <a href="#/tasks?status=${encodeURIComponent(k)}" style="text-decoration:none">
                    <div class="panel" style="min-width:120px;text-align:center">
                        <div class="panel-body">
                            <div style="font-size:2rem;color:${color}">${icon}</div>
                            <div style="font-size:1.5rem;color:var(--nerv-white);font-weight:bold">${count}</div>
                            <div style="font-size:var(--font-size-sm);color:var(--nerv-dim-green)">${label}</div>
                        </div>
                    </div>
                </a>
            `;
        }).join('');

        const total   = stats.total ?? Object.values(stats).reduce((a,b)=>a+b,0);
        const ready   = stats.ready ?? '—';
        const leadH   = stats.avg_lead_time_hours ?? 0;
        const leadStr = leadH > 0
            ? (leadH >= 24 ? `${(leadH / 24).toFixed(1)}d` : `${leadH.toFixed(1)}h`) + ' avg lead'
            : null;

        return `
            <div class="panel-title">// STATUS OVERVIEW</div>
            <div style="display:flex;flex-wrap:wrap;gap:.75rem;margin-bottom:.75rem">
                ${cards}
            </div>
            <div style="color:var(--nerv-dim-green);font-size:var(--font-size-sm);margin-bottom:.75rem">
                <span style="color:var(--nerv-white)">${total}</span> total •
                ${ready !== '—' ? `<span style="color:var(--nerv-green)">${ready}</span> ready` : ''}
                ${leadStr ? ` • <span style="color:var(--nerv-amber)">${leadStr}</span>` : ''}
            </div>
        `;
    }

    function renderPriorityCounts(counts) {
        if (!counts || Object.keys(counts).length === 0) return '';
        const data = [0,1,2,3,4].map(p => [`P${p}`, counts[p] ?? counts[String(p)] ?? 0]);
        const colors = Object.fromEntries(data.map(([k], i) => [k, PRIORITY_COLORS[i] || '#555']));
        const max = Math.max(...data.map(([,v]) => v), 1);
        return `
            <div class="panel" style="margin-bottom:.75rem">
                <div class="panel-title">// PRIORITY DISTRIBUTION</div>
                <div class="panel-body">
                    ${barChart(data, colors, max, '/tasks?priority=')}
                </div>
            </div>
        `;
    }

    function renderTypeCounts(counts) {
        if (!counts || Object.keys(counts).length === 0) return '';
        const data = Object.entries(counts).sort((a,b) => b[1]-a[1]);
        const colors = {};
        data.forEach(([k]) => colors[k] = 'var(--nerv-orange)');
        const max = Math.max(...data.map(([,v]) => v), 1);
        return `
            <div class="panel" style="margin-bottom:.75rem">
                <div class="panel-title">// TYPE DISTRIBUTION</div>
                <div class="panel-body">
                    ${barChart(data, colors, max, '/tasks?type=')}
                </div>
            </div>
        `;
    }

    function renderEpics(epics) {
        if (!Array.isArray(epics) || epics.length === 0) return '';
        const rows = epics.map(e => {
            const pct   = e.progress_pct ?? (e.total_children > 0 ? e.closed_children / e.total_children * 100 : 0);
            const total = e.total_children ?? 0;
            const done  = e.closed_children ?? 0;
            return `
                <div style="margin-bottom:.75rem">
                    <div style="display:flex;justify-content:space-between;margin-bottom:.2rem">
                        <a href="#/tasks/${esc(e.id)}" class="task-id" style="font-size:var(--font-size-sm)">${esc(e.id)}</a>
                        <span style="color:var(--nerv-dim-green);font-size:var(--font-size-sm)">${done}/${total} (${pct.toFixed(0)}%)</span>
                    </div>
                    <div style="color:var(--nerv-white);font-size:var(--font-size-sm);margin-bottom:.2rem">${esc(e.title || '')}</div>
                    <div style="background:var(--bg-card);height:6px;width:100%">
                        <div style="width:${pct.toFixed(1)}%;background:var(--nerv-green);height:100%;transition:width .3s"></div>
                    </div>
                </div>
            `;
        }).join('');

        return `
            <div class="panel" style="margin-bottom:.75rem">
                <div class="panel-title">// EPIC PROGRESS</div>
                <div class="panel-body">${rows}</div>
            </div>
        `;
    }

    function renderReady(tasks) {
        if (!Array.isArray(tasks) || tasks.length === 0) return '';
        const rows = tasks.slice(0, 5).map(t => `
            <div style="display:flex;gap:.5rem;align-items:center;margin-bottom:.3rem">
                <span class="priority-label priority-label-${t.priority ?? 4}">P${t.priority ?? 4}</span>
                <a href="#/tasks/${esc(t.id)}" class="task-id">${esc(t.id)}</a>
                <span style="color:var(--nerv-white);font-size:var(--font-size-sm)">${esc(t.title)}</span>
            </div>
        `).join('');

        return `
            <div class="panel" style="margin-bottom:.75rem">
                <div class="panel-title">// READY WORK</div>
                <div class="panel-body">${rows}</div>
            </div>
        `;
    }

    function staleDays(iso) {
        if (!iso) return 0;
        return Math.floor((Date.now() - new Date(iso).getTime()) / 86400000);
    }

    function renderStale(tasks) {
        if (!Array.isArray(tasks) || tasks.length === 0) return '';
        // Sort by staleness (oldest first)
        const sorted = [...tasks].sort((a, b) => {
            const da = new Date(a.updated_at || a.created_at || 0);
            const db = new Date(b.updated_at || b.created_at || 0);
            return da - db;
        });

        const rows = sorted.map(t => {
            const days = staleDays(t.updated_at || t.created_at);
            const statusIcon = STATUS_ICONS[t.status] || '?';
            const statusColor = STATUS_COLORS[t.status] || 'var(--nerv-dim-green)';
            return `
                <div class="stale-row" style="display:flex;gap:.5rem;align-items:center;margin-bottom:.5rem;padding:.4rem .5rem;background:var(--bg-card);border-left:2px solid var(--nerv-red)">
                    <span class="priority-label priority-label-${t.priority ?? 4}" style="flex-shrink:0">P${t.priority ?? 4}</span>
                    <span style="color:${statusColor};flex-shrink:0;font-size:var(--font-size-sm)" title="${esc(t.status)}">${statusIcon}</span>
                    <a href="#/tasks/${esc(t.id)}" class="task-id" style="flex-shrink:0">${esc(t.id)}</a>
                    <span style="color:var(--nerv-white);font-size:var(--font-size-sm);flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(t.title)}</span>
                    <span style="color:var(--nerv-red);font-size:var(--font-size-sm);flex-shrink:0;min-width:3rem;text-align:right">${days}d</span>
                    <div style="display:flex;gap:.25rem;flex-shrink:0">
                        <button class="stale-action" data-action="claim" data-id="${esc(t.id)}" title="Claim"
                            style="background:none;border:1px solid var(--nerv-amber);color:var(--nerv-amber);cursor:pointer;padding:1px 6px;font-size:var(--font-size-sm);font-family:inherit">CLAIM</button>
                        <button class="stale-action" data-action="close" data-id="${esc(t.id)}" title="Close as stale"
                            style="background:none;border:1px solid var(--nerv-red);color:var(--nerv-red);cursor:pointer;padding:1px 6px;font-size:var(--font-size-sm);font-family:inherit">CLOSE</button>
                        <button class="stale-action" data-action="deprioritize" data-id="${esc(t.id)}" title="Lower priority"
                            style="background:none;border:1px solid var(--nerv-dim-green);color:var(--nerv-dim-green);cursor:pointer;padding:1px 6px;font-size:var(--font-size-sm);font-family:inherit">P-</button>
                    </div>
                </div>
            `;
        }).join('');

        return `
            <div class="panel" style="margin-bottom:.75rem">
                <div class="panel-title" style="display:flex;justify-content:space-between;align-items:center">
                    <span>// STALE ISSUES <span style="color:var(--nerv-red)">(${tasks.length})</span></span>
                    <span style="color:var(--nerv-dim-green);font-size:var(--font-size-sm)">not updated in 7+ days</span>
                </div>
                <div class="panel-body" id="stale-list">${rows}</div>
            </div>
        `;
    }

    async function handleStaleAction(action, id, btnEl) {
        const origText = btnEl.textContent;
        btnEl.textContent = '...';
        btnEl.disabled = true;
        try {
            if (action === 'claim') {
                await API.claimTask(id);
            } else if (action === 'close') {
                await API.closeTask(id, 'Closed as stale — no activity');
            } else if (action === 'deprioritize') {
                // Get current task details to determine new priority
                const task = await API.getTask(id);
                const curPrio = task.priority ?? 2;
                const newPrio = Math.min(curPrio + 1, 4);
                await API.updateTask(id, { priority: newPrio });
            }
            // Remove the row from the UI
            const row = btnEl.closest('.stale-row');
            if (row) {
                row.style.opacity = '0.3';
                setTimeout(() => row.remove(), 300);
            }
        } catch (err) {
            btnEl.textContent = 'ERR';
            btnEl.style.color = 'var(--nerv-red)';
            setTimeout(() => { btnEl.textContent = origText; btnEl.disabled = false; btnEl.style.color = ''; }, 2000);
        }
    }

    let _refreshTimer = null;

    async function fetchAll() {
        const [statsRes, priorityRes, typeRes, epicsRes, readyRes, staleRes] = await Promise.allSettled([
            fetch('/api/stats').then(r => r.json()),
            fetch('/api/stats/counts?group_by=priority').then(r => r.json()),
            fetch('/api/stats/counts?group_by=type').then(r => r.json()),
            fetch('/api/epics').then(r => r.json()),
            fetch('/api/tasks/ready').then(r => r.json()),
            fetch('/api/tasks/stale?days=7').then(r => r.json()),
        ]);
        return {
            stats:    statsRes.status    === 'fulfilled' ? statsRes.value    : null,
            priority: priorityRes.status === 'fulfilled' ? priorityRes.value : null,
            type:     typeRes.status     === 'fulfilled' ? typeRes.value     : null,
            epics:    epicsRes.status    === 'fulfilled' ? epicsRes.value    : null,
            ready:    readyRes.status    === 'fulfilled' ? readyRes.value    : null,
            stale:    staleRes.status    === 'fulfilled' ? staleRes.value    : null,
        };
    }

    async function render(el) {
        if (_refreshTimer) { clearInterval(_refreshTimer); _refreshTimer = null; }

        el.innerHTML = `
            <div style="display:flex;align-items:center;justify-content:space-between;margin-bottom:.75rem">
                <span style="color:var(--nerv-dim-green)">// DASHBOARD</span>
                <span id="dash-refresh-status" style="color:var(--nerv-dim-green);font-size:var(--font-size-sm)"></span>
            </div>
            <div id="dash-content"><div class="loading">// LOADING...</div></div>
        `;

        const content = document.getElementById('dash-content');
        const refreshStatus = document.getElementById('dash-refresh-status');

        async function load() {
            try {
                const d = await fetchAll();

                // ready tasks may be wrapped in {tasks:[...]}
                const readyTasks = Array.isArray(d.ready) ? d.ready : (d.ready?.tasks || []);
                const epics      = Array.isArray(d.epics) ? d.epics : (d.epics?.epics || []);
                const staleTasks = Array.isArray(d.stale) ? d.stale : [];

                content.innerHTML = `
                    ${d.stats    ? renderStats(d.stats)           : ''}
                    ${staleTasks.length ? renderStale(staleTasks)  : ''}
                    ${d.priority ? renderPriorityCounts(d.priority) : ''}
                    ${d.type     ? renderTypeCounts(d.type)        : ''}
                    ${epics.length ? renderEpics(epics)            : ''}
                    ${readyTasks.length ? renderReady(readyTasks)  : ''}
                `;

                // Wire up stale triage action buttons
                const staleList = document.getElementById('stale-list');
                if (staleList) {
                    staleList.addEventListener('click', (e) => {
                        const btn = e.target.closest('.stale-action');
                        if (!btn) return;
                        const action = btn.dataset.action;
                        const id = btn.dataset.id;
                        if (action && id) handleStaleAction(action, id, btn);
                    });
                }
                if (refreshStatus) {
                    refreshStatus.textContent = `refreshed ${new Date().toLocaleTimeString()}`;
                }
            } catch (err) {
                content.innerHTML = `<div class="empty-state" style="color:var(--nerv-red)">Error: ${esc(err.message)}</div>`;
            }
        }

        await load();
        _refreshTimer = setInterval(load, 30_000);

        // Clean up timer when navigating away
        window.addEventListener('hashchange', () => {
            if (_refreshTimer) { clearInterval(_refreshTimer); _refreshTimer = null; }
        }, { once: true });
    }

    return { render };
})();
