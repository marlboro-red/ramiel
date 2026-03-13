/** Graph view — D3.js force-directed dependency graph (bdview-ckk.10) */

const GraphView = (() => {
    const D3_CDN = 'https://cdn.jsdelivr.net/npm/d3@7/dist/d3.min.js';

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
        'var(--nerv-red)',    // P0
        'var(--nerv-orange)', // P1
        'var(--nerv-amber)',  // P2
        'var(--nerv-dim-green)', // P3
        '#555',              // P4
    ];
    const EDGE_COLORS = {
        'blocks':       'var(--nerv-red)',
        'parent-child': 'var(--nerv-orange)',
        'related':      'var(--nerv-dim-green)',
    };

    function esc(s) {
        return String(s || '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
    }

    function loadD3() {
        return new Promise((resolve, reject) => {
            if (window.d3) { resolve(window.d3); return; }
            const s = document.createElement('script');
            s.src = D3_CDN;
            s.onload  = () => resolve(window.d3);
            s.onerror = () => reject(new Error('Failed to load D3'));
            document.head.appendChild(s);
        });
    }

    function renderControls(el, centerId, currentFilters) {
        const statusOpts = ['all','open','in_progress','blocked','closed','deferred']
            .map(s => `<option value="${s}" ${currentFilters.status===s?'selected':''}>${s}</option>`)
            .join('');

        return `
            <div style="display:flex;gap:.75rem;align-items:center;flex-wrap:wrap;margin-bottom:.75rem">
                <span style="color:var(--nerv-dim-green);font-size:var(--font-size-sm)">// GRAPH</span>
                ${centerId ? `<span style="color:var(--nerv-orange);font-size:var(--font-size-sm)">centered: ${esc(centerId)}</span>` : ''}
                <div style="display:flex;gap:.5rem;align-items:center">
                    <label style="color:var(--nerv-dim-green);font-size:var(--font-size-sm)">status:</label>
                    <select id="graph-status-filter" class="filter-select" style="font-size:var(--font-size-sm)">${statusOpts}</select>
                </div>
                <button class="btn" id="graph-reset-zoom" style="font-size:var(--font-size-sm)">Reset Zoom</button>
                <button class="btn" id="graph-fullscreen" style="font-size:var(--font-size-sm)">⛶ Fullscreen</button>
                ${centerId ? `<a href="#/graph" class="btn" style="font-size:var(--font-size-sm)">Full Graph</a>` : ''}
            </div>
        `;
    }

    function renderLegend() {
        const statuses = Object.entries(STATUS_ICONS).map(([s, icon]) =>
            `<span style="color:${STATUS_COLORS[s]};font-size:var(--font-size-sm)">${icon} ${s}</span>`
        ).join(' ');
        const edges = Object.entries(EDGE_COLORS).map(([t, c]) =>
            `<span style="font-size:var(--font-size-sm)"><span style="color:${c}">──</span> ${t}</span>`
        ).join(' ');
        return `
            <div style="margin-top:.5rem;display:flex;flex-wrap:wrap;gap:.75rem">
                ${statuses}
                <span style="color:var(--nerv-dim-green)">|</span>
                ${edges}
            </div>
        `;
    }

    async function renderGraph(container, data, centerId) {
        const d3 = await loadD3();

        // Filter to status if needed
        const statusFilter = document.getElementById('graph-status-filter')?.value || 'all';

        let { nodes, edges } = data;
        if (statusFilter !== 'all') {
            const visibleIds = new Set(nodes.filter(n => n.status === statusFilter).map(n => n.id));
            nodes = nodes.filter(n => visibleIds.has(n.id));
            edges = edges.filter(e => visibleIds.has(e.source) && visibleIds.has(e.target));
        }

        if (nodes.length === 0) {
            container.innerHTML = '<div class="empty-state">No nodes to display.</div>';
            return;
        }

        const W = container.clientWidth  || 900;
        const H = Math.max(400, Math.min(700, nodes.length * 40));

        container.innerHTML = '';

        const svg = d3.select(container)
            .append('svg')
            .attr('width',  '100%')
            .attr('height', H)
            .style('background', 'var(--bg-default)')
            .style('display', 'block');

        const zoom = d3.zoom()
            .scaleExtent([0.1, 5])
            .on('zoom', e => g.attr('transform', e.transform));

        svg.call(zoom);

        const g = svg.append('g');

        // Arrow markers
        const defs = svg.append('defs');
        Object.entries(EDGE_COLORS).forEach(([type, color]) => {
            defs.append('marker')
                .attr('id', `arrow-${type}`)
                .attr('viewBox', '0 -5 10 10')
                .attr('refX', 22)
                .attr('refY', 0)
                .attr('markerWidth', 6)
                .attr('markerHeight', 6)
                .attr('orient', 'auto')
                .append('path')
                .attr('d', 'M0,-5L10,0L0,5')
                .attr('fill', color);
        });

        // Build simulation
        const nodeMap = new Map(nodes.map(n => [n.id, { ...n }]));
        const simLinks = edges
            .filter(e => nodeMap.has(e.source) && nodeMap.has(e.target))
            .map(e => ({ source: e.source, target: e.target, type: e.type || 'related' }));

        const simNodes = nodes.map(n => ({ ...n }));
        if (centerId) {
            const cn = simNodes.find(n => n.id === centerId);
            if (cn) { cn.fx = W / 2; cn.fy = H / 2; }
        }

        const simulation = d3.forceSimulation(simNodes)
            .force('link', d3.forceLink(simLinks).id(d => d.id).distance(140).strength(0.8))
            .force('charge', d3.forceManyBody().strength(-300))
            .force('collision', d3.forceCollide(50))
            .force('center', d3.forceCenter(W / 2, H / 2));

        // Draw edges
        const link = g.append('g').selectAll('line')
            .data(simLinks).enter().append('line')
            .attr('stroke', d => EDGE_COLORS[d.type] || EDGE_COLORS.related)
            .attr('stroke-width', 1.5)
            .attr('stroke-opacity', 0.7)
            .attr('marker-end', d => `url(#arrow-${d.type || 'related'})`);

        // Draw nodes (rectangles)
        const nodeG = g.append('g').selectAll('g')
            .data(simNodes).enter().append('g')
            .attr('cursor', 'pointer')
            .call(d3.drag()
                .on('start', (event, d) => { if (!event.active) simulation.alphaTarget(0.3).restart(); d.fx = d.x; d.fy = d.y; })
                .on('drag',  (event, d) => { d.fx = event.x; d.fy = event.y; })
                .on('end',   (event, d) => { if (!event.active) simulation.alphaTarget(0); if (!centerId || d.id !== centerId) { d.fx = null; d.fy = null; } })
            )
            .on('click', (event, d) => {
                event.stopPropagation();
                showInfo(d);
            })
            .on('dblclick', (event, d) => {
                event.stopPropagation();
                window.location.hash = '#/tasks/' + encodeURIComponent(d.id);
            });

        const BOX_W = 110, BOX_H = 36;

        nodeG.append('rect')
            .attr('x', -BOX_W/2).attr('y', -BOX_H/2)
            .attr('width', BOX_W).attr('height', BOX_H)
            .attr('rx', 3)
            .attr('fill', 'var(--bg-card)')
            .attr('stroke', d => STATUS_COLORS[d.status] || STATUS_COLORS.open)
            .attr('stroke-width', d => (d.id === centerId ? 2.5 : 1.5));

        nodeG.append('text')
            .attr('y', -8)
            .attr('text-anchor', 'middle')
            .attr('fill', 'var(--nerv-orange)')
            .attr('font-size', '10px')
            .attr('font-family', 'monospace')
            .text(d => d.id);

        nodeG.append('text')
            .attr('y', 8)
            .attr('text-anchor', 'middle')
            .attr('fill', 'var(--nerv-white)')
            .attr('font-size', '9px')
            .attr('font-family', 'monospace')
            .text(d => {
                const t = d.title || '';
                return t.length > 14 ? t.slice(0, 13) + '…' : t;
            });

        nodeG.append('text')
            .attr('y', 20)
            .attr('text-anchor', 'middle')
            .attr('fill', d => STATUS_COLORS[d.status] || STATUS_COLORS.open)
            .attr('font-size', '9px')
            .attr('font-family', 'monospace')
            .text(d => STATUS_ICONS[d.status] || '?');

        simulation.on('tick', () => {
            link
                .attr('x1', d => d.source.x).attr('y1', d => d.source.y)
                .attr('x2', d => d.target.x).attr('y2', d => d.target.y);
            nodeG.attr('transform', d => `translate(${d.x},${d.y})`);
        });

        // Reset zoom button
        document.getElementById('graph-reset-zoom')?.addEventListener('click', () => {
            svg.transition().duration(300).call(zoom.transform, d3.zoomIdentity);
        });

        // Fullscreen
        document.getElementById('graph-fullscreen')?.addEventListener('click', () => {
            const svgEl = container.querySelector('svg');
            if (svgEl) {
                if (document.fullscreenElement) document.exitFullscreen();
                else svgEl.requestFullscreen?.();
            }
        });

        svg.on('click', () => clearInfo());
    }

    let _infoEl = null;

    function showInfo(node) {
        if (!_infoEl) return;
        const pri = node.priority != null ? `P${node.priority}` : '';
        _infoEl.innerHTML = `
            <div style="display:flex;gap:.75rem;align-items:center;flex-wrap:wrap">
                <a href="#/tasks/${esc(node.id)}" class="task-id" style="font-size:var(--font-size-base)">${esc(node.id)}</a>
                <span style="color:var(--nerv-white)">${esc(node.title)}</span>
                <span class="badge badge-${node.status}" style="font-size:var(--font-size-sm)">${STATUS_ICONS[node.status]||'?'} ${node.status}</span>
                ${pri ? `<span class="priority-label priority-label-${node.priority}">${pri}</span>` : ''}
                ${node.issue_type ? `<span style="color:var(--nerv-dim-green);font-size:var(--font-size-sm)">${esc(node.issue_type)}</span>` : ''}
                <a href="#/graph/${esc(node.id)}" class="btn" style="font-size:var(--font-size-sm)">Center</a>
                <a href="#/tasks/${esc(node.id)}" class="btn" style="font-size:var(--font-size-sm)">Detail →</a>
            </div>
        `;
        _infoEl.style.display = 'block';
    }

    function clearInfo() {
        if (_infoEl) _infoEl.style.display = 'none';
    }

    async function render(el, centerId) {
        el.innerHTML = `
            <div id="graph-controls"></div>
            <div class="panel">
                <div class="panel-body" id="graph-canvas" style="padding:0;min-height:400px">
                    <div class="loading">// LOADING GRAPH...</div>
                </div>
            </div>
            <div id="graph-info" style="display:none;margin-top:.5rem;padding:.5rem .75rem;border:1px solid var(--border-default)"></div>
            <div id="graph-legend" style="margin-top:.5rem;padding:.5rem .75rem;border:1px solid var(--border-default)">
                ${renderLegend()}
            </div>
        `;

        _infoEl = document.getElementById('graph-info');
        const controls = document.getElementById('graph-controls');
        const canvas   = document.getElementById('graph-canvas');

        const filters = { status: 'all' };
        controls.innerHTML = renderControls(el, centerId, filters);

        // Status filter change
        document.getElementById('graph-status-filter')?.addEventListener('change', async () => {
            canvas.innerHTML = '<div class="loading">// RELOADING...</div>';
            try {
                const data = centerId
                    ? await fetch(`/api/graph/${encodeURIComponent(centerId)}?format=json`).then(r=>r.json())
                    : await fetch('/api/graph?format=json').then(r=>r.json());
                await renderGraph(canvas, data, centerId);
            } catch(err) {
                canvas.innerHTML = `<div class="empty-state" style="color:var(--nerv-red)">Error: ${esc(err.message)}</div>`;
            }
        });

        try {
            const url = centerId
                ? `/api/graph/${encodeURIComponent(centerId)}?format=json`
                : '/api/graph?format=json';
            const data = await fetch(url).then(r => {
                if (!r.ok) throw new Error(`${r.status} ${r.statusText}`);
                return r.json();
            });
            await renderGraph(canvas, data, centerId);
        } catch (err) {
            canvas.innerHTML = `<div class="empty-state" style="color:var(--nerv-red)">Failed to load graph: ${esc(err.message)}</div>`;
        }
    }

    return { render };
})();
