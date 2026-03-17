/** Velocity charts and burndown dashboard (ramiel-y5v) */

const VelocityView = (() => {
    let _refreshTimer = null;

    function esc(s) {
        return String(s || '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
    }

    function fmtHours(h) {
        if (h >= 24) return `${(h / 24).toFixed(1)}d`;
        return `${h.toFixed(1)}h`;
    }

    // ── D3 chart helpers ─────────────────────────────────────────────────

    const COLORS = {
        green:   '#39FF14',
        orange:  '#FF6B00',
        amber:   '#CC9500',
        red:     '#CC3030',
        purple:  '#C800FF',
        dimGreen:'#1A5C0A',
        white:   '#d4e5d4',
        muted:   '#7a8f7a',
        bg:      '#08090a',
        card:    '#131615',
        border:  '#1e2820',
    };

    const MARGIN = { top: 24, right: 20, bottom: 32, left: 48 };

    function makeChartSvg(container, width, height) {
        const svg = d3.select(container)
            .append('svg')
            .attr('width', width)
            .attr('height', height)
            .style('display', 'block');
        return svg;
    }

    function addAxes(svg, xScale, yScale, width, height) {
        svg.append('g')
            .attr('transform', `translate(0,${height - MARGIN.bottom})`)
            .call(d3.axisBottom(xScale).ticks(6).tickSize(0))
            .call(g => g.select('.domain').attr('stroke', COLORS.border))
            .call(g => g.selectAll('text')
                .attr('fill', COLORS.muted)
                .attr('font-size', '10px')
                .attr('transform', 'rotate(-30)')
                .attr('text-anchor', 'end'));

        svg.append('g')
            .attr('transform', `translate(${MARGIN.left},0)`)
            .call(d3.axisLeft(yScale).ticks(5).tickSize(0))
            .call(g => g.select('.domain').attr('stroke', COLORS.border))
            .call(g => g.selectAll('text')
                .attr('fill', COLORS.muted)
                .attr('font-size', '10px'));

        svg.append('g')
            .attr('transform', `translate(${MARGIN.left},0)`)
            .call(d3.axisLeft(yScale).ticks(5).tickSize(-(width - MARGIN.left - MARGIN.right)).tickFormat(''))
            .call(g => g.select('.domain').remove())
            .call(g => g.selectAll('line').attr('stroke', COLORS.border).attr('stroke-opacity', 0.5));
    }

    // ── Throughput bar chart (from weekly history snapshots) ──────────────

    function renderThroughputChart(container, history, avgThroughput) {
        if (!history || history.length === 0) {
            container.innerHTML = '<div style="color:var(--text-tertiary);padding:1rem;text-align:center">No throughput data</div>';
            return;
        }

        const w = container.clientWidth || 500;
        const h = 200;
        const svg = makeChartSvg(container, w, h);

        const x = d3.scaleBand()
            .domain(history.map(d => d.week_start))
            .range([MARGIN.left, w - MARGIN.right])
            .padding(0.3);

        const maxY = Math.max(d3.max(history, d => d.closed) || 1, 1);
        const y = d3.scaleLinear()
            .domain([0, maxY * 1.2])
            .range([h - MARGIN.bottom, MARGIN.top]);

        addAxes(svg, x, y, w, h);

        svg.selectAll('.bar')
            .data(history)
            .join('rect')
            .attr('class', 'bar')
            .attr('x', d => x(d.week_start))
            .attr('y', d => y(d.closed))
            .attr('width', x.bandwidth())
            .attr('height', d => Math.max(h - MARGIN.bottom - y(d.closed), 0))
            .attr('fill', COLORS.green)
            .attr('opacity', 0.75);

        if (avgThroughput > 0) {
            svg.append('line')
                .attr('x1', MARGIN.left)
                .attr('x2', w - MARGIN.right)
                .attr('y1', y(avgThroughput))
                .attr('y2', y(avgThroughput))
                .attr('stroke', COLORS.orange)
                .attr('stroke-dasharray', '4,3')
                .attr('stroke-width', 1.5);

            svg.append('text')
                .attr('x', w - MARGIN.right - 4)
                .attr('y', y(avgThroughput) - 4)
                .attr('text-anchor', 'end')
                .attr('fill', COLORS.orange)
                .attr('font-size', '10px')
                .text(`avg ${avgThroughput.toFixed(1)}/wk`);
        }
    }

    // ── Backlog area chart (from weekly history snapshots) ────────────────

    function renderBacklogChart(container, history) {
        if (!history || history.length === 0) {
            container.innerHTML = '<div style="color:var(--text-tertiary);padding:1rem;text-align:center">No snapshot data</div>';
            return;
        }

        const w = container.clientWidth || 500;
        const h = 200;
        const svg = makeChartSvg(container, w, h);

        const parseDate = d3.timeParse('%Y-%m-%d');
        const data = history.map(d => ({
            date: parseDate(d.week_start),
            open: d.open_total,
            closed: d.closed_total,
        })).filter(d => d.date);

        if (data.length === 0) return;

        const x = d3.scaleTime()
            .domain(d3.extent(data, d => d.date))
            .range([MARGIN.left, w - MARGIN.right]);

        const maxY = d3.max(data, d => d.open + d.closed) || 1;
        const y = d3.scaleLinear()
            .domain([0, maxY * 1.1])
            .range([h - MARGIN.bottom, MARGIN.top]);

        addAxes(svg, x, y, w, h);

        // Closed area (bottom)
        svg.append('path')
            .datum(data)
            .attr('fill', COLORS.dimGreen)
            .attr('opacity', 0.6)
            .attr('d', d3.area()
                .x(d => x(d.date))
                .y0(h - MARGIN.bottom)
                .y1(d => y(d.closed)));

        // Open area (on top of closed)
        svg.append('path')
            .datum(data)
            .attr('fill', COLORS.amber)
            .attr('opacity', 0.4)
            .attr('d', d3.area()
                .x(d => x(d.date))
                .y0(d => y(d.closed))
                .y1(d => y(d.closed + d.open)));

        // Open+closed total line
        svg.append('path')
            .datum(data)
            .attr('fill', 'none')
            .attr('stroke', COLORS.amber)
            .attr('stroke-width', 1.5)
            .attr('d', d3.line()
                .x(d => x(d.date))
                .y(d => y(d.closed + d.open)));

        // Legend
        const legend = svg.append('g')
            .attr('transform', `translate(${MARGIN.left + 8},${MARGIN.top})`);

        [{ label: 'Open', color: COLORS.amber }, { label: 'Closed', color: COLORS.dimGreen }]
            .forEach((item, i) => {
                const g = legend.append('g').attr('transform', `translate(${i * 70}, 0)`);
                g.append('rect').attr('width', 10).attr('height', 10).attr('fill', item.color).attr('opacity', 0.7);
                g.append('text').attr('x', 14).attr('y', 9).attr('fill', COLORS.muted).attr('font-size', '10px').text(item.label);
            });
    }

    // ── Lead time chart (avg + p90 horizontal lines from metrics) ────────

    function renderLeadTimePanel(container, metrics) {
        const avgH = metrics.avg_lead_time_hours;
        const p90H = metrics.p90_lead_time_hours;

        if (avgH === 0 && p90H === 0) {
            container.innerHTML = '<div style="color:var(--text-tertiary);padding:1rem;text-align:center">No lead time data</div>';
            return;
        }

        const w = container.clientWidth || 500;
        const h = 180;
        const svg = makeChartSvg(container, w, h);

        const maxH = Math.max(avgH, p90H) * 1.3;
        const y = d3.scaleLinear()
            .domain([0, maxH])
            .range([h - MARGIN.bottom, MARGIN.top]);

        // Y axis
        svg.append('g')
            .attr('transform', `translate(${MARGIN.left},0)`)
            .call(d3.axisLeft(y).ticks(5).tickSize(0).tickFormat(v => fmtHours(v)))
            .call(g => g.select('.domain').attr('stroke', COLORS.border))
            .call(g => g.selectAll('text').attr('fill', COLORS.muted).attr('font-size', '10px'));

        // Grid
        svg.append('g')
            .attr('transform', `translate(${MARGIN.left},0)`)
            .call(d3.axisLeft(y).ticks(5).tickSize(-(w - MARGIN.left - MARGIN.right)).tickFormat(''))
            .call(g => g.select('.domain').remove())
            .call(g => g.selectAll('line').attr('stroke', COLORS.border).attr('stroke-opacity', 0.5));

        // Average line
        svg.append('line')
            .attr('x1', MARGIN.left).attr('x2', w - MARGIN.right)
            .attr('y1', y(avgH)).attr('y2', y(avgH))
            .attr('stroke', COLORS.amber).attr('stroke-width', 2);

        svg.append('text')
            .attr('x', MARGIN.left + 8).attr('y', y(avgH) - 6)
            .attr('fill', COLORS.amber).attr('font-size', '11px')
            .text(`Mean: ${fmtHours(avgH)}`);

        // P90 line
        svg.append('line')
            .attr('x1', MARGIN.left).attr('x2', w - MARGIN.right)
            .attr('y1', y(p90H)).attr('y2', y(p90H))
            .attr('stroke', COLORS.orange).attr('stroke-width', 2)
            .attr('stroke-dasharray', '6,3');

        svg.append('text')
            .attr('x', MARGIN.left + 8).attr('y', y(p90H) - 6)
            .attr('fill', COLORS.orange).attr('font-size', '11px')
            .text(`P90: ${fmtHours(p90H)}`);
    }

    // ── Epic burndown ────────────────────────────────────────────────────

    function renderEpicBurndown(container, epics, avgThroughput) {
        if (!epics || epics.length === 0) {
            container.innerHTML = '<div style="color:var(--text-tertiary);padding:1rem;text-align:center">No epic data</div>';
            return;
        }

        const rows = epics.map(e => {
            const total = e.total_children || 0;
            const closed = e.closed_children || 0;
            const pct = e.progress_pct ?? (total > 0 ? (closed / total * 100) : 0);
            const remaining = e.open_children ?? (total - closed);

            // Projected completion
            let projectionHtml = '';
            if (remaining > 0 && avgThroughput > 0) {
                const weeksLeft = remaining / avgThroughput;
                if (weeksLeft < 1) {
                    projectionHtml = `<span style="color:${COLORS.green}">~${Math.ceil(weeksLeft * 7)}d left</span>`;
                } else {
                    projectionHtml = `<span style="color:${COLORS.amber}">~${weeksLeft.toFixed(1)}w left</span>`;
                }
            } else if (remaining === 0 && total > 0) {
                projectionHtml = `<span style="color:${COLORS.green}">COMPLETE</span>`;
            }

            return `
                <div style="margin-bottom:.75rem">
                    <div style="display:flex;justify-content:space-between;margin-bottom:.2rem;align-items:center">
                        <a href="#/tasks/${esc(e.epic_id)}" class="task-id" style="font-size:var(--font-size-sm)">${esc(e.epic_id)}</a>
                        <span style="color:var(--nerv-dim-green);font-size:11px">${closed}/${total} (${pct.toFixed(0)}%)</span>
                    </div>
                    <div style="color:var(--nerv-white);font-size:12px;margin-bottom:.3rem">${esc(e.epic_title)}</div>
                    <div style="background:var(--bg-card);height:8px;width:100%;border:1px solid var(--nerv-border)">
                        <div style="width:${pct.toFixed(1)}%;background:${pct >= 100 ? COLORS.green : COLORS.amber};height:100%;transition:width .3s"></div>
                    </div>
                    <div style="display:flex;justify-content:space-between;font-size:10px;margin-top:2px">
                        <span style="color:var(--text-tertiary)">${remaining} remaining</span>
                        ${projectionHtml}
                    </div>
                </div>
            `;
        }).join('');

        container.innerHTML = rows;
    }

    // ── Metric summary cards ─────────────────────────────────────────────

    function renderMetricCards(metrics) {
        const throughput = metrics.throughput_4w_avg;
        const meanLT = metrics.avg_lead_time_hours;
        const p90LT = metrics.p90_lead_time_hours;
        const backlogTrend = metrics.backlog_trend;
        const trendDir = metrics.backlog_trend_direction;

        const trendIcon = trendDir === 'growing' ? '&#9650;' : trendDir === 'shrinking' ? '&#9660;' : '&#9654;';
        const trendColor = trendDir === 'growing' ? COLORS.red : trendDir === 'shrinking' ? COLORS.green : COLORS.muted;

        return `
            <div style="display:flex;flex-wrap:wrap;gap:.75rem;margin-bottom:1rem">
                <div class="panel" style="min-width:140px;text-align:center;flex:1">
                    <div class="panel-body" style="padding:.75rem">
                        <div style="font-size:1.5rem;color:${COLORS.green};font-weight:bold">${throughput.toFixed(1)}</div>
                        <div style="font-size:11px;color:${COLORS.muted}">CLOSED/WEEK (4w avg)</div>
                    </div>
                </div>
                <div class="panel" style="min-width:140px;text-align:center;flex:1">
                    <div class="panel-body" style="padding:.75rem">
                        <div style="font-size:1.5rem;color:${trendColor};font-weight:bold">${trendIcon} ${Math.abs(backlogTrend)}</div>
                        <div style="font-size:11px;color:${COLORS.muted}">BACKLOG TREND (4w)</div>
                    </div>
                </div>
                <div class="panel" style="min-width:140px;text-align:center;flex:1">
                    <div class="panel-body" style="padding:.75rem">
                        <div style="font-size:1.5rem;color:${COLORS.amber};font-weight:bold">${fmtHours(meanLT)}</div>
                        <div style="font-size:11px;color:${COLORS.muted}">MEAN LEAD TIME</div>
                    </div>
                </div>
                <div class="panel" style="min-width:140px;text-align:center;flex:1">
                    <div class="panel-body" style="padding:.75rem">
                        <div style="font-size:1.5rem;color:${COLORS.orange};font-weight:bold">${fmtHours(p90LT)}</div>
                        <div style="font-size:11px;color:${COLORS.muted}">P90 LEAD TIME</div>
                    </div>
                </div>
            </div>
        `;
    }

    // ── Main render ──────────────────────────────────────────────────────

    async function render(el) {
        if (_refreshTimer) { clearInterval(_refreshTimer); _refreshTimer = null; }

        el.innerHTML = `
            <div style="display:flex;align-items:center;justify-content:space-between;margin-bottom:.75rem">
                <span style="color:var(--nerv-dim-green)">// VELOCITY &amp; BURNDOWN</span>
                <span id="vel-refresh-status" style="color:var(--nerv-dim-green);font-size:11px"></span>
            </div>
            <div id="vel-content"><div class="loading-state">// LOADING VELOCITY DATA...</div></div>
        `;

        const content = document.getElementById('vel-content');
        const refreshStatus = document.getElementById('vel-refresh-status');

        async function load() {
            try {
                const [metrics, history, burndown] = await Promise.all([
                    API.getVelocityMetrics(),
                    API.getVelocityHistory(12),
                    API.getEpicsBurndown(),
                ]);

                content.innerHTML = `
                    ${renderMetricCards(metrics)}
                    <div style="display:grid;grid-template-columns:1fr 1fr;gap:1rem;margin-bottom:1rem" id="vel-charts-grid">
                        <div class="panel">
                            <div class="panel-title">// WEEKLY THROUGHPUT</div>
                            <div class="panel-body" id="chart-throughput"></div>
                        </div>
                        <div class="panel">
                            <div class="panel-title">// BACKLOG OVER TIME</div>
                            <div class="panel-body" id="chart-backlog"></div>
                        </div>
                    </div>
                    <div style="display:grid;grid-template-columns:1fr 1fr;gap:1rem">
                        <div class="panel">
                            <div class="panel-title">// LEAD TIME</div>
                            <div class="panel-body" id="chart-leadtime"></div>
                        </div>
                        <div class="panel">
                            <div class="panel-title">// EPIC BURNDOWN</div>
                            <div class="panel-body" id="el-burndown" style="padding:.75rem"></div>
                        </div>
                    </div>
                `;

                requestAnimationFrame(() => {
                    renderThroughputChart(
                        document.getElementById('chart-throughput'),
                        history,
                        metrics.throughput_4w_avg
                    );
                    renderBacklogChart(
                        document.getElementById('chart-backlog'),
                        history
                    );
                    renderLeadTimePanel(
                        document.getElementById('chart-leadtime'),
                        metrics
                    );
                    renderEpicBurndown(
                        document.getElementById('el-burndown'),
                        burndown,
                        metrics.throughput_4w_avg
                    );
                });

                if (refreshStatus) {
                    refreshStatus.textContent = `refreshed ${new Date().toLocaleTimeString()}`;
                }
            } catch (err) {
                content.innerHTML = `<div class="empty-state" style="color:var(--nerv-red)">Error: ${esc(err.message)}</div>`;
            }
        }

        await load();
        _refreshTimer = setInterval(load, 60_000);

        // Also refresh on WebSocket task events (debounced)
        let _wsDebounce = null;
        function onLiveUpdate() {
            if (_wsDebounce) clearTimeout(_wsDebounce);
            _wsDebounce = setTimeout(load, 2000);
        }
        if (window.LiveUpdateBus) {
            LiveUpdateBus.subscribe(onLiveUpdate);
        }

        window.addEventListener('hashchange', () => {
            if (_refreshTimer) { clearInterval(_refreshTimer); _refreshTimer = null; }
            if (_wsDebounce) { clearTimeout(_wsDebounce); _wsDebounce = null; }
            if (window.LiveUpdateBus) LiveUpdateBus.unsubscribe(onLiveUpdate);
        }, { once: true });
    }

    return { render };
})();
