/** Critical path dashboard view — impact scores, bottlenecks, critical path (ramiel-7ml) */

const CriticalPathView = (() => {
    function esc(s) {
        return String(s || '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
    }

    function renderRankedTasks(tasks) {
        if (!Array.isArray(tasks) || tasks.length === 0) {
            return '<div class="empty-state">No ready tasks with impact data</div>';
        }
        const rows = tasks.map(t => {
            const cpBadge = t.on_critical_path
                ? '<span style="color:var(--nerv-orange);font-weight:bold;margin-left:.25rem" title="On critical path">*</span>'
                : '';
            const scoreBar = t.impact_score > 0
                ? `<div style="background:var(--nerv-orange);height:4px;width:${Math.min(t.impact_score * 2, 100)}%;margin-top:2px"></div>`
                : '';
            return `
                <div style="display:flex;gap:.5rem;align-items:center;margin-bottom:.5rem;padding:.25rem 0">
                    <span style="width:3.5rem;text-align:right;color:var(--nerv-white);font-weight:bold;font-size:var(--font-size-sm)">
                        ${t.impact_score > 0 ? t.impact_score.toFixed(0) : '-'}
                    </span>
                    <span class="priority-label priority-label-${t.priority ?? 4}" style="flex-shrink:0">P${t.priority ?? 4}</span>
                    <div style="flex:1;min-width:0">
                        <div style="display:flex;align-items:center;gap:.25rem">
                            <a href="#/tasks/${esc(t.id)}" class="task-id">${esc(t.id)}</a>
                            ${cpBadge}
                            <span style="color:var(--nerv-white);font-size:var(--font-size-sm);white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${esc(t.title)}</span>
                        </div>
                        ${scoreBar}
                    </div>
                </div>
            `;
        }).join('');

        return `
            <div class="panel" style="margin-bottom:.75rem">
                <div class="panel-title">// IMPACT-RANKED READY TASKS</div>
                <div class="panel-body">${rows}</div>
            </div>
        `;
    }

    function renderBottlenecks(bottlenecks) {
        if (!Array.isArray(bottlenecks) || bottlenecks.length === 0) {
            return '';
        }
        const cards = bottlenecks.slice(0, 3).map(b => {
            const unblocked = b.directly_unblocked || [];
            const unblockedLinks = unblocked.slice(0, 5).map(id =>
                `<a href="#/tasks/${esc(id)}" class="task-id" style="font-size:var(--font-size-xs)">${esc(id)}</a>`
            ).join(', ');
            return `
                <div class="panel" style="min-width:200px;flex:1">
                    <div class="panel-body" style="text-align:center">
                        <div style="font-size:1.5rem;color:var(--nerv-orange);font-weight:bold">${b.impact_score.toFixed(0)}</div>
                        <div style="font-size:var(--font-size-sm);color:var(--nerv-dim-green);margin-bottom:.25rem">impact score</div>
                        <a href="#/tasks/${esc(b.task_id)}" class="task-id" style="font-size:var(--font-size-sm)">${esc(b.task_id)}</a>
                        <div style="color:var(--nerv-white);font-size:var(--font-size-sm);margin:.25rem 0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${esc(b.title)}</div>
                        <div style="color:var(--nerv-dim-green);font-size:var(--font-size-xs)">
                            unblocks ${b.fan_out} task${b.fan_out !== 1 ? 's' : ''}
                        </div>
                        ${unblockedLinks ? `<div style="margin-top:.25rem">${unblockedLinks}</div>` : ''}
                    </div>
                </div>
            `;
        }).join('');

        return `
            <div class="panel-title">// TOP BOTTLENECKS</div>
            <div style="display:flex;flex-wrap:wrap;gap:.75rem;margin-bottom:.75rem">
                ${cards}
            </div>
        `;
    }

    function renderCriticalPath(path) {
        if (!Array.isArray(path) || path.length === 0) {
            return '<div class="empty-state">No critical path (no blocking dependencies)</div>';
        }
        const steps = path.map((t, i) => {
            const arrow = i < path.length - 1
                ? '<div style="text-align:center;color:var(--nerv-dim-green);font-size:var(--font-size-sm);margin:.25rem 0">|</div>'
                : '';
            const statusColor = t.status === 'closed' ? 'var(--nerv-purple)'
                : t.status === 'in_progress' ? 'var(--nerv-amber)'
                : t.status === 'blocked' ? 'var(--nerv-red)'
                : 'var(--nerv-dim-green)';
            return `
                <div style="display:flex;align-items:center;gap:.5rem;padding:.25rem .5rem;border-left:2px solid var(--nerv-orange)">
                    <span style="width:1.5rem;text-align:center;color:var(--nerv-dim-green);font-size:var(--font-size-xs)">${i + 1}</span>
                    <span class="priority-label priority-label-${t.priority ?? 4}" style="flex-shrink:0">P${t.priority ?? 4}</span>
                    <a href="#/tasks/${esc(t.id)}" class="task-id" style="font-size:var(--font-size-sm)">${esc(t.id)}</a>
                    <span style="color:var(--nerv-white);font-size:var(--font-size-sm);flex:1;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${esc(t.title)}</span>
                    <span style="color:${statusColor};font-size:var(--font-size-xs);flex-shrink:0">${esc(t.status)}</span>
                </div>
                ${arrow}
            `;
        }).join('');

        return `
            <div class="panel" style="margin-bottom:.75rem">
                <div class="panel-title">// CRITICAL PATH SEQUENCE</div>
                <div class="panel-body">${steps}</div>
            </div>
        `;
    }

    let _refreshTimer = null;

    async function fetchAll() {
        const [rankedRes, bottleneckRes, cpRes] = await Promise.allSettled([
            API.getRankedTasks(),
            API.getBottlenecks(),
            API.getCriticalPath(),
        ]);
        return {
            ranked:      rankedRes.status     === 'fulfilled' ? rankedRes.value     : null,
            bottlenecks: bottleneckRes.status  === 'fulfilled' ? bottleneckRes.value : null,
            criticalPath: cpRes.status         === 'fulfilled' ? cpRes.value         : null,
        };
    }

    async function render(el) {
        if (_refreshTimer) { clearInterval(_refreshTimer); _refreshTimer = null; }

        el.innerHTML = `
            <div style="display:flex;align-items:center;justify-content:space-between;margin-bottom:.75rem">
                <span style="color:var(--nerv-dim-green)">// CRITICAL PATH</span>
                <span id="cp-refresh-status" style="color:var(--nerv-dim-green);font-size:var(--font-size-sm)"></span>
            </div>
            <div id="cp-content"><div class="loading">// COMPUTING IMPACT SCORES...</div></div>
        `;

        const content = document.getElementById('cp-content');
        const refreshStatus = document.getElementById('cp-refresh-status');

        async function load() {
            try {
                const d = await fetchAll();
                content.innerHTML = `
                    ${d.bottlenecks ? renderBottlenecks(d.bottlenecks) : ''}
                    ${d.ranked      ? renderRankedTasks(d.ranked)      : ''}
                    ${d.criticalPath ? renderCriticalPath(d.criticalPath) : ''}
                `;
                if (refreshStatus) {
                    refreshStatus.textContent = `refreshed ${new Date().toLocaleTimeString()}`;
                }
            } catch (err) {
                content.innerHTML = `<div class="empty-state" style="color:var(--nerv-red)">Error: ${esc(err.message)}</div>`;
            }
        }

        await load();
        _refreshTimer = setInterval(load, 30_000);

        window.addEventListener('hashchange', () => {
            if (_refreshTimer) { clearInterval(_refreshTimer); _refreshTimer = null; }
        }, { once: true });
    }

    return { render };
})();
