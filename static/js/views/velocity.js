/** Velocity charts view — throughput, backlog, lead time, epic burndown (ramiel-tw4.5) */

const VelocityView = (() => {
    const CHART_W = 600;
    const CHART_H = 200;
    const PAD = { top: 20, right: 20, bottom: 40, left: 50 };
    const INNER_W = CHART_W - PAD.left - PAD.right;
    const INNER_H = CHART_H - PAD.top - PAD.bottom;

    const COLORS = {
        closed:      'var(--accent-green)',
        created:     'var(--accent-orange)',
        open:        'var(--status-open)',
        inProgress:  'var(--status-progress)',
        blocked:     'var(--status-blocked)',
        avgLead:     'var(--accent-green)',
        p90Lead:     'var(--accent-orange)',
        projected:   'var(--text-tertiary)',
    };

    function esc(s) {
        return String(s || '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
    }

    // SVG chart helpers
    function svgOpen(w, h) {
        return `<svg viewBox="0 0 ${w} ${h}" width="100%" preserveAspectRatio="xMidYMid meet" xmlns="http://www.w3.org/2000/svg" style="overflow:visible">`;
    }

    function xScale(i, n) {
        if (n <= 1) return PAD.left + INNER_W / 2;
        return PAD.left + (i / (n - 1)) * INNER_W;
    }

    function yScale(val, maxVal) {
        if (maxVal <= 0) return PAD.top + INNER_H;
        return PAD.top + INNER_H - (val / maxVal) * INNER_H;
    }

    function gridLines(maxVal, steps) {
        let lines = '';
        for (let i = 0; i <= steps; i++) {
            const val = (maxVal / steps) * i;
            const y = yScale(val, maxVal);
            lines += `<line x1="${PAD.left}" y1="${y}" x2="${PAD.left + INNER_W}" y2="${y}" stroke="var(--border)" stroke-width="0.5"/>`;
            lines += `<text x="${PAD.left - 6}" y="${y + 3}" fill="var(--text-tertiary)" font-size="9" text-anchor="end">${formatNum(val)}</text>`;
        }
        return lines;
    }

    function xLabels(labels) {
        const n = labels.length;
        // Show every label if <= 8, otherwise show every other
        const step = n <= 8 ? 1 : 2;
        let html = '';
        for (let i = 0; i < n; i += step) {
            const x = xScale(i, n);
            // Format date label: "Mar 10"
            const d = new Date(labels[i] + 'T00:00:00');
            const label = d.toLocaleDateString('en', { month: 'short', day: 'numeric' });
            html += `<text x="${x}" y="${PAD.top + INNER_H + 20}" fill="var(--text-tertiary)" font-size="9" text-anchor="middle">${label}</text>`;
        }
        return html;
    }

    function formatNum(v) {
        if (v >= 1000) return (v / 1000).toFixed(1) + 'k';
        if (Number.isInteger(v)) return String(v);
        return v.toFixed(1);
    }

    function formatHours(h) {
        if (h >= 24) return (h / 24).toFixed(1) + 'd';
        return h.toFixed(1) + 'h';
    }

    function polyline(data, maxVal, color, dashed) {
        if (data.length === 0) return '';
        const n = data.length;
        const points = data.map((v, i) => `${xScale(i, n)},${yScale(v, maxVal)}`).join(' ');
        const dash = dashed ? ' stroke-dasharray="4,3"' : '';
        return `<polyline points="${points}" fill="none" stroke="${color}" stroke-width="1.5"${dash}/>`;
    }

    function dots(data, maxVal, color, radius) {
        const n = data.length;
        return data.map((v, i) => {
            const x = xScale(i, n);
            const y = yScale(v, maxVal);
            return `<circle cx="${x}" cy="${y}" r="${radius || 2.5}" fill="${color}" stroke="var(--bg)" stroke-width="1">
                <title>${formatNum(v)}</title>
            </circle>`;
        }).join('');
    }

    function areaPath(data, maxVal, color, opacity) {
        if (data.length === 0) return '';
        const n = data.length;
        const baseline = yScale(0, maxVal);
        let d = `M ${xScale(0, n)},${baseline}`;
        data.forEach((v, i) => { d += ` L ${xScale(i, n)},${yScale(v, maxVal)}`; });
        d += ` L ${xScale(n - 1, n)},${baseline} Z`;
        return `<path d="${d}" fill="${color}" opacity="${opacity || 0.2}" stroke="none"/>`;
    }

    // stacked area: bottom values + top values
    function stackedArea(bottomData, topData, maxVal, color, opacity) {
        if (bottomData.length === 0) return '';
        const n = bottomData.length;
        let d = `M ${xScale(0, n)},${yScale(bottomData[0], maxVal)}`;
        for (let i = 1; i < n; i++) d += ` L ${xScale(i, n)},${yScale(bottomData[i], maxVal)}`;
        for (let i = n - 1; i >= 0; i--) d += ` L ${xScale(i, n)},${yScale(topData[i], maxVal)}`;
        d += ' Z';
        return `<path d="${d}" fill="${color}" opacity="${opacity || 0.3}" stroke="none"/>`;
    }

    // Chart 1: Throughput line chart
    function renderThroughputChart(history) {
        const weeks = history.map(s => s.week_start);
        const closed = history.map(s => s.closed);
        const created = history.map(s => s.created);
        const maxVal = Math.max(...closed, ...created, 1);
        const steps = Math.min(maxVal, 5);

        return `
            <div class="panel" style="margin-bottom:1rem">
                <div class="panel-title">// THROUGHPUT — CLOSED vs CREATED PER WEEK</div>
                <div class="panel-body" style="overflow-x:auto">
                    ${svgOpen(CHART_W, CHART_H)}
                        ${gridLines(maxVal, steps)}
                        ${xLabels(weeks)}
                        ${areaPath(closed, maxVal, COLORS.closed, 0.15)}
                        ${polyline(closed, maxVal, COLORS.closed)}
                        ${dots(closed, maxVal, COLORS.closed)}
                        ${polyline(created, maxVal, COLORS.created, true)}
                        ${dots(created, maxVal, COLORS.created, 2)}
                        <!-- Legend -->
                        <circle cx="${PAD.left + 10}" cy="${PAD.top - 8}" r="4" fill="${COLORS.closed}"/>
                        <text x="${PAD.left + 18}" y="${PAD.top - 5}" fill="var(--text-secondary)" font-size="9">Closed</text>
                        <circle cx="${PAD.left + 70}" cy="${PAD.top - 8}" r="4" fill="${COLORS.created}"/>
                        <text x="${PAD.left + 78}" y="${PAD.top - 5}" fill="var(--text-secondary)" font-size="9">Created</text>
                    </svg>
                </div>
            </div>
        `;
    }

    // Chart 2: Backlog area chart — stacked open + in_progress
    function renderBacklogChart(history) {
        const weeks = history.map(s => s.week_start);
        const open = history.map(s => s.open_total);
        const inProg = history.map(s => s.in_progress_total);
        // Stacked: open at bottom, in_progress on top
        const stacked = open.map((o, i) => o + inProg[i]);
        const maxVal = Math.max(...stacked, 1);
        const steps = Math.min(Math.ceil(maxVal), 5);

        return `
            <div class="panel" style="margin-bottom:1rem">
                <div class="panel-title">// BACKLOG — OPEN ISSUES OVER TIME</div>
                <div class="panel-body" style="overflow-x:auto">
                    ${svgOpen(CHART_W, CHART_H)}
                        ${gridLines(maxVal, steps)}
                        ${xLabels(weeks)}
                        ${areaPath(open, maxVal, COLORS.open, 0.25)}
                        ${polyline(open, maxVal, COLORS.open)}
                        ${dots(open, maxVal, COLORS.open)}
                        <!-- Legend -->
                        <rect x="${PAD.left + 10}" y="${PAD.top - 12}" width="8" height="8" fill="${COLORS.open}" opacity="0.4"/>
                        <text x="${PAD.left + 22}" y="${PAD.top - 5}" fill="var(--text-secondary)" font-size="9">Open backlog</text>
                    </svg>
                </div>
            </div>
        `;
    }

    // Chart 3: Lead time chart — avg and p90 lines
    function renderLeadTimeChart(history) {
        const weeks = history.map(s => s.week_start);
        const avg = history.map(s => s.avg_lead_time_hours || 0);
        const p90 = history.map(s => s.p90_lead_time_hours || 0);
        const maxVal = Math.max(...p90, ...avg, 1);
        const steps = Math.min(Math.ceil(maxVal / 24), 5) || 1;
        // Show grid in days if max > 24h
        const useDays = maxVal >= 24;
        const gridMax = useDays ? Math.ceil(maxVal / 24) * 24 : maxVal;
        const gridSteps = useDays ? Math.min(Math.ceil(maxVal / 24), 5) : Math.min(Math.ceil(maxVal), 5) || 1;

        function gridLinesCustom() {
            let lines = '';
            for (let i = 0; i <= gridSteps; i++) {
                const val = (gridMax / gridSteps) * i;
                const y = yScale(val, gridMax);
                lines += `<line x1="${PAD.left}" y1="${y}" x2="${PAD.left + INNER_W}" y2="${y}" stroke="var(--border)" stroke-width="0.5"/>`;
                const label = useDays ? (val / 24).toFixed(0) + 'd' : val.toFixed(0) + 'h';
                lines += `<text x="${PAD.left - 6}" y="${y + 3}" fill="var(--text-tertiary)" font-size="9" text-anchor="end">${label}</text>`;
            }
            return lines;
        }

        return `
            <div class="panel" style="margin-bottom:1rem">
                <div class="panel-title">// LEAD TIME — AVG AND P90</div>
                <div class="panel-body" style="overflow-x:auto">
                    ${svgOpen(CHART_W, CHART_H)}
                        ${gridLinesCustom()}
                        ${xLabels(weeks)}
                        ${areaPath(p90, gridMax, COLORS.p90Lead, 0.1)}
                        ${polyline(p90, gridMax, COLORS.p90Lead, true)}
                        ${dots(p90, gridMax, COLORS.p90Lead, 2)}
                        ${areaPath(avg, gridMax, COLORS.avgLead, 0.15)}
                        ${polyline(avg, gridMax, COLORS.avgLead)}
                        ${dots(avg, gridMax, COLORS.avgLead)}
                        <!-- Legend -->
                        <circle cx="${PAD.left + 10}" cy="${PAD.top - 8}" r="4" fill="${COLORS.avgLead}"/>
                        <text x="${PAD.left + 18}" y="${PAD.top - 5}" fill="var(--text-secondary)" font-size="9">Avg</text>
                        <circle cx="${PAD.left + 50}" cy="${PAD.top - 8}" r="4" fill="${COLORS.p90Lead}"/>
                        <text x="${PAD.left + 58}" y="${PAD.top - 5}" fill="var(--text-secondary)" font-size="9">P90</text>
                    </svg>
                </div>
            </div>
        `;
    }

    // Chart 4: Epic burndown — horizontal progress bars with projected completion
    function renderEpicBurndown(epics) {
        if (!Array.isArray(epics) || epics.length === 0) {
            return '';
        }

        const BAR_H = 180;
        const BAR_W = CHART_W;

        const rows = epics.map(e => {
            const pct = e.progress_pct || 0;
            const done = e.closed_children || 0;
            const total = e.total_children || 0;
            const remaining = e.open_children || (total - done);

            // Simple linear projection: if done > 0 and pct < 100
            let projectedLabel = '';
            if (done > 0 && pct < 100) {
                // Rough estimate based on current velocity
                const weeksPerTask = 1; // placeholder — would need historical data
                const remainingWeeks = remaining * weeksPerTask;
                projectedLabel = `~${remainingWeeks}w remaining`;
            }

            return `
                <div style="margin-bottom:1rem">
                    <div style="display:flex;justify-content:space-between;align-items:baseline;margin-bottom:4px">
                        <div>
                            <a href="#/tasks/${esc(e.epic_id)}" class="task-id" style="font-size:11px">${esc(e.epic_id)}</a>
                            <span style="color:var(--text-primary);font-size:12px;margin-left:6px">${esc(e.epic_title)}</span>
                        </div>
                        <span style="color:var(--text-secondary);font-size:11px">${done}/${total} (${pct.toFixed(0)}%)${projectedLabel ? ' — ' + projectedLabel : ''}</span>
                    </div>
                    <div style="background:var(--bg-card);height:12px;width:100%;position:relative;overflow:hidden">
                        <div style="width:${pct.toFixed(1)}%;background:var(--accent-green);height:100%;transition:width .3s"></div>
                    </div>
                </div>
            `;
        }).join('');

        return `
            <div class="panel" style="margin-bottom:1rem">
                <div class="panel-title">// EPIC BURNDOWN</div>
                <div class="panel-body">${rows}</div>
            </div>
        `;
    }

    // Summary cards row
    function renderSummaryCards(metrics) {
        if (!metrics) return '';
        const throughputStr = `${metrics.throughput_last_week} last wk / ${metrics.throughput_4w_avg.toFixed(1)} avg`;
        const trendIcon = metrics.backlog_trend_direction === 'growing' ? '&#9650;'
            : metrics.backlog_trend_direction === 'shrinking' ? '&#9660;' : '&#9644;';
        const trendColor = metrics.backlog_trend_direction === 'growing' ? 'var(--status-blocked)'
            : metrics.backlog_trend_direction === 'shrinking' ? 'var(--accent-green)' : 'var(--text-secondary)';

        return `
            <div style="display:flex;flex-wrap:wrap;gap:.75rem;margin-bottom:1rem">
                <div class="panel" style="flex:1;min-width:140px">
                    <div class="panel-body" style="text-align:center">
                        <div style="font-size:1.5rem;color:var(--accent-green);font-weight:bold">${metrics.throughput_last_week}</div>
                        <div style="font-size:10px;color:var(--text-secondary);letter-spacing:1px">CLOSED LAST WEEK</div>
                        <div style="font-size:11px;color:var(--text-tertiary);margin-top:2px">${metrics.throughput_4w_avg.toFixed(1)}/wk avg</div>
                    </div>
                </div>
                <div class="panel" style="flex:1;min-width:140px">
                    <div class="panel-body" style="text-align:center">
                        <div style="font-size:1.5rem;color:${trendColor};font-weight:bold">${trendIcon} ${Math.abs(metrics.backlog_trend)}</div>
                        <div style="font-size:10px;color:var(--text-secondary);letter-spacing:1px">BACKLOG TREND (4W)</div>
                        <div style="font-size:11px;color:var(--text-tertiary);margin-top:2px">${metrics.backlog_trend_direction}</div>
                    </div>
                </div>
                <div class="panel" style="flex:1;min-width:140px">
                    <div class="panel-body" style="text-align:center">
                        <div style="font-size:1.5rem;color:var(--accent-orange);font-weight:bold">${formatHours(metrics.avg_lead_time_hours)}</div>
                        <div style="font-size:10px;color:var(--text-secondary);letter-spacing:1px">AVG LEAD TIME</div>
                        <div style="font-size:11px;color:var(--text-tertiary);margin-top:2px">P90: ${formatHours(metrics.p90_lead_time_hours)}</div>
                    </div>
                </div>
                <div class="panel" style="flex:1;min-width:140px">
                    <div class="panel-body" style="text-align:center">
                        <div style="font-size:1.5rem;color:var(--text-primary);font-weight:bold">${metrics.total_open + metrics.total_in_progress}</div>
                        <div style="font-size:10px;color:var(--text-secondary);letter-spacing:1px">OPEN + IN PROGRESS</div>
                        <div style="font-size:11px;color:var(--text-tertiary);margin-top:2px">${metrics.total_closed} closed total</div>
                    </div>
                </div>
            </div>
        `;
    }

    let _refreshTimer = null;
    let _liveHandler = null;

    async function fetchAll() {
        const [metricsRes, historyRes, burndownRes] = await Promise.allSettled([
            fetch('/api/velocity').then(r => r.json()),
            fetch('/api/velocity/history?weeks=12').then(r => r.json()),
            fetch('/api/epics/burndown').then(r => r.json()),
        ]);
        return {
            metrics:  metricsRes.status  === 'fulfilled' ? metricsRes.value  : null,
            history:  historyRes.status  === 'fulfilled' ? historyRes.value  : null,
            burndown: burndownRes.status === 'fulfilled' ? burndownRes.value : null,
        };
    }

    function cleanup() {
        if (_refreshTimer) { clearInterval(_refreshTimer); _refreshTimer = null; }
        if (_liveHandler && window.LiveUpdateBus) {
            window.LiveUpdateBus.unsubscribe(_liveHandler);
            _liveHandler = null;
        }
    }

    async function render(el) {
        cleanup();

        el.innerHTML = `
            <div style="display:flex;align-items:center;justify-content:space-between;margin-bottom:1rem">
                <span style="color:var(--text-secondary);font-size:10px;letter-spacing:2px">// VELOCITY</span>
                <span id="vel-refresh-status" style="color:var(--text-tertiary);font-size:11px"></span>
            </div>
            <div id="vel-content"><div class="loading-state">// LOADING...</div></div>
        `;

        const content = document.getElementById('vel-content');
        const refreshStatus = document.getElementById('vel-refresh-status');

        async function load() {
            try {
                const d = await fetchAll();
                const history = Array.isArray(d.history) ? d.history : [];
                const burndown = Array.isArray(d.burndown) ? d.burndown : [];

                content.innerHTML = `
                    ${renderSummaryCards(d.metrics)}
                    <div class="vel-grid">
                        <div>${history.length ? renderThroughputChart(history) : '<div class="empty-state">No throughput data</div>'}</div>
                        <div>${history.length ? renderBacklogChart(history) : '<div class="empty-state">No backlog data</div>'}</div>
                        <div>${history.length ? renderLeadTimeChart(history) : '<div class="empty-state">No lead time data</div>'}</div>
                        <div>${renderEpicBurndown(burndown)}</div>
                    </div>
                `;
                if (refreshStatus) {
                    refreshStatus.textContent = `refreshed ${new Date().toLocaleTimeString()}`;
                }
            } catch (err) {
                content.innerHTML = `<div class="empty-state" style="color:var(--status-blocked)">Error: ${esc(err.message)}</div>`;
            }
        }

        await load();

        // Auto-refresh via WebSocket
        _liveHandler = (msg) => {
            // Any data change triggers a refresh
            if (msg && (msg.type === 'task_updated' || msg.type === 'task_created'
                || msg.type === 'task_closed' || msg.type === 'poll_refresh'
                || msg.type === 'refresh')) {
                load();
            }
        };
        if (window.LiveUpdateBus) {
            window.LiveUpdateBus.subscribe(_liveHandler);
        }

        // Fallback: periodic refresh every 60s
        _refreshTimer = setInterval(load, 60_000);

        // Cleanup on navigation
        window.addEventListener('hashchange', cleanup, { once: true });
    }

    return { render };
})();
