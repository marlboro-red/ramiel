/**
 * Interactive dependency graph view — D3.js force-directed + iframe embed.
 * Routes:
 *   /#/graph      → full project graph
 *   /#/graph/:id  → centered on a specific task
 *
 * Two display modes:
 *   D3   — custom force-directed SVG graph (default)
 *   EMBED — bd graph --html embedded in an iframe
 */
const GraphView = (() => {
  /* ── Color palette ──────────────────────────────────────────────────────── */
  const STATUS_COLORS = {
    open:        '#39FF14',
    ready:       '#39FF14',
    in_progress: '#FFB800',
    blocked:     '#FF2020',
    closed:      '#1A5C0A',
    deferred:    '#C800FF',
    unknown:     '#4A7050',
  };
  const STATUS_ICONS = {
    open:        '◇',
    ready:       '◇',
    in_progress: '◆',
    blocked:     '▬',
    closed:      '■',
    deferred:    '◈',
    unknown:     '?',
  };
  const EDGE_COLORS = {
    'parent-child': '#1A5C0A',
    'blocks':       '#FF2020',
    'tracks':       '#FFB800',
    'related':      '#39FF14',
    'caused-by':    '#FF6B00',
    'validates':    '#C800FF',
    'supersedes':   '#4488FF',
  };
  const EDGE_COLOR_DEFAULT = '#2A5030';

  /* ── State ──────────────────────────────────────────────────────────────── */
  let currentId        = null;
  let currentDepth     = 2;
  let currentDirection = 'both';
  let currentLayout    = 'force';   // 'force' | 'tree'
  let currentMode      = 'd3';      // 'd3' | 'iframe'
  let simulation       = null;
  let zoomBehavior     = null;
  let graphData        = null;

  /* ── Public render entry point ──────────────────────────────────────────── */
  async function render(container, id) {
    currentId = id || null;
    container.innerHTML = buildShell(id);
    bindControls(container);

    // Load D3 lazily from CDN if not yet available
    if (!window.d3) {
      setStatus('Loading D3.js…');
      try {
        await loadD3();
      } catch (_) {
        setStatus('Failed to load D3.js. Check network.', true);
        return;
      }
    }
    await loadAndRender();
  }

  /* ── HTML shell ─────────────────────────────────────────────────────────── */
  function buildShell(id) {
    const depthControls = id ? `
      <div class="control-group">
        <label>DEPTH</label>
        <button class="btn btn-xs" data-ctrl="depth" data-val="1">1</button>
        <button class="btn btn-xs active" data-ctrl="depth" data-val="2">2</button>
        <button class="btn btn-xs" data-ctrl="depth" data-val="3">3</button>
        <button class="btn btn-xs" data-ctrl="depth" data-val="0">ALL</button>
      </div>
      <div class="control-group">
        <label>DIR</label>
        <button class="btn btn-xs" data-ctrl="direction" data-val="up">UP</button>
        <button class="btn btn-xs active" data-ctrl="direction" data-val="both">BOTH</button>
        <button class="btn btn-xs" data-ctrl="direction" data-val="down">DOWN</button>
      </div>` : '';

    return `
      <div class="graph-page">
        <div class="graph-header">
          <h2 class="page-title">
            GRAPH${id ? ' — <span class="graph-center-id">' + escHtml(id) + '</span>' : ''}
          </h2>
          <div class="graph-controls">
            <div class="control-group">
              <label>MODE</label>
              <button class="btn btn-xs active" data-ctrl="mode" data-val="d3">D3</button>
              <button class="btn btn-xs" data-ctrl="mode" data-val="iframe">EMBED</button>
            </div>
            <div class="control-group" id="ctrl-layout">
              <label>LAYOUT</label>
              <button class="btn btn-xs active" data-ctrl="layout" data-val="force">FORCE</button>
              <button class="btn btn-xs" data-ctrl="layout" data-val="tree">TREE</button>
            </div>
            ${depthControls}
            <div class="control-group">
              <label>STATUS</label>
              <button class="btn btn-xs active" data-ctrl="status-filter" data-val="all">ALL</button>
              <button class="btn btn-xs" data-ctrl="status-filter" data-val="open">OPEN</button>
              <button class="btn btn-xs" data-ctrl="status-filter" data-val="in_progress">PROG</button>
              <button class="btn btn-xs" data-ctrl="status-filter" data-val="blocked">BLKD</button>
              <button class="btn btn-xs" data-ctrl="status-filter" data-val="closed">CLSD</button>
            </div>
            <button class="btn btn-xs" id="btn-reset-zoom" title="Reset zoom">⊙ RESET</button>
            <button class="btn btn-xs" id="btn-fullscreen" title="Toggle fullscreen">⛶</button>
          </div>
        </div>

        <div class="graph-body">
          <div class="graph-container" id="graph-container">
            <div id="graph-status" class="graph-status-msg">Initializing…</div>
            <svg id="graph-svg" style="display:none; width:100%; height:100%;"></svg>
            <iframe id="graph-iframe"
              style="display:none; width:100%; height:100%; border:none;"
              sandbox="allow-scripts allow-same-origin">
            </iframe>
          </div>

          <!-- Legend -->
          <div class="graph-legend" id="graph-legend">
            <div class="legend-section">STATUS</div>
            ${Object.entries(STATUS_ICONS)
                .filter(([s]) => !['ready', 'unknown'].includes(s))
                .map(([s, icon]) =>
                  `<div class="legend-row">
                    <span style="color:${STATUS_COLORS[s]}">${icon}</span>
                    <span>${s.replace('_', ' ')}</span>
                  </div>`)
                .join('')}
            <div class="legend-section" style="margin-top:8px">EDGES</div>
            ${Object.entries(EDGE_COLORS).map(([t, c]) =>
                `<div class="legend-row">
                  <span style="color:${c}">→</span>
                  <span>${t}</span>
                </div>`)
              .join('')}
          </div>
        </div>

        <!-- Info panel (shown on node click) -->
        <div class="graph-info-panel" id="graph-info-panel" style="display:none"></div>
      </div>`;
  }

  /* ── Control binding ────────────────────────────────────────────────────── */
  function bindControls(container) {
    container.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-ctrl]');
      if (!btn) return;
      const ctrl = btn.dataset.ctrl;
      const val  = btn.dataset.val;

      // Toggle active within the group
      const group = btn.closest('.control-group');
      if (group) {
        group.querySelectorAll('[data-ctrl]').forEach(b => b.classList.remove('active'));
        btn.classList.add('active');
      }

      switch (ctrl) {
        case 'mode':          switchMode(val); break;
        case 'layout':        currentLayout = val; if (graphData) renderD3Graph(graphData); break;
        case 'depth':         currentDepth = parseInt(val); loadAndRender(); break;
        case 'direction':     currentDirection = val; loadAndRender(); break;
        case 'status-filter': if (graphData) renderD3Graph(graphData); break;
      }
    });

    document.getElementById('btn-reset-zoom')
      ?.addEventListener('click', resetZoom);
    document.getElementById('btn-fullscreen')
      ?.addEventListener('click', toggleFullscreen);
  }

  function switchMode(mode) {
    currentMode = mode;
    const svgEl    = document.getElementById('graph-svg');
    const iframeEl = document.getElementById('graph-iframe');
    const ctrlLayout = document.getElementById('ctrl-layout');

    if (mode === 'iframe') {
      if (svgEl)    svgEl.style.display = 'none';
      if (ctrlLayout) ctrlLayout.style.display = 'none';
      if (iframeEl) {
        iframeEl.style.display = 'block';
        const url = currentId
          ? `/api/graph/${encodeURIComponent(currentId)}?format=html`
          : '/api/graph?format=html';
        iframeEl.src = url;
      }
      hideInfoPanel();
    } else {
      if (iframeEl) { iframeEl.style.display = 'none'; iframeEl.src = ''; }
      if (ctrlLayout) ctrlLayout.style.display = '';
      if (graphData) renderD3Graph(graphData);
    }
  }

  /* ── D3 loading ─────────────────────────────────────────────────────────── */
  function loadD3() {
    return new Promise((resolve, reject) => {
      const s = document.createElement('script');
      s.src = 'https://d3js.org/d3.v7.min.js';
      s.onload  = resolve;
      s.onerror = reject;
      document.head.appendChild(s);
    });
  }

  /* ── Data loading ───────────────────────────────────────────────────────── */
  async function loadAndRender() {
    if (currentMode === 'iframe') return; // iframe fetches itself
    setStatus('Loading graph data…');
    try {
      const data = currentId
        ? await API.getGraph(currentId, currentDepth, currentDirection)
        : await API.getFullGraph();
      graphData = data;
      setStatus('');
      renderD3Graph(data);
    } catch (err) {
      setStatus('Error: ' + err.message, true);
    }
  }

  /* ── D3 rendering ───────────────────────────────────────────────────────── */
  function getStatusFilter() {
    const btn = document.querySelector('[data-ctrl="status-filter"].active');
    return btn ? btn.dataset.val : 'all';
  }

  function filterData(data) {
    const f = getStatusFilter();
    if (f === 'all') return data;
    const allowed = new Set(data.nodes.filter(n => n.status === f).map(n => n.id));
    return {
      ...data,
      nodes: data.nodes.filter(n => allowed.has(n.id)),
      edges: data.edges.filter(e => allowed.has(edgeId(e, 'source')) && allowed.has(edgeId(e, 'target'))),
    };
  }

  function edgeId(e, side) {
    const v = e[side];
    return typeof v === 'object' ? v.id : v;
  }

  function renderD3Graph(rawData) {
    const data = filterData(rawData);
    if (currentMode !== 'd3') return;

    const svgEl = document.getElementById('graph-svg');
    if (!svgEl || !window.d3) return;
    svgEl.style.display = 'block';

    const container = document.getElementById('graph-container');
    const W = container?.clientWidth  || 900;
    const H = container?.clientHeight || 580;

    if (simulation) { simulation.stop(); simulation = null; }

    const svgSel = d3.select(svgEl).attr('width', W).attr('height', H);
    svgSel.selectAll('*').remove();

    if (data.nodes.length === 0) {
      svgSel.append('text')
        .attr('x', W / 2).attr('y', H / 2)
        .attr('text-anchor', 'middle')
        .attr('fill', '#4A7050').attr('font-family', 'monospace')
        .text('No tasks match the current filter');
      return;
    }

    // Arrowhead markers
    const defs = svgSel.append('defs');
    const allEdgeTypes = ['parent-child','blocks','tracks','related','caused-by','validates','supersedes','default'];
    allEdgeTypes.forEach(t => {
      const color = EDGE_COLORS[t] || EDGE_COLOR_DEFAULT;
      defs.append('marker')
        .attr('id', `arr-${t.replace(/[^a-z0-9]/g, '-')}`)
        .attr('viewBox', '0 -5 10 10')
        .attr('refX', 32).attr('refY', 0)
        .attr('markerWidth', 6).attr('markerHeight', 6)
        .attr('orient', 'auto')
        .append('path').attr('d', 'M0,-5L10,0L0,5').attr('fill', color);
    });

    // Zoom
    zoomBehavior = d3.zoom().scaleExtent([0.05, 5])
      .on('zoom', ev => g.attr('transform', ev.transform));
    svgSel.call(zoomBehavior);

    const g = svgSel.append('g');

    if (currentLayout === 'tree' && data.center) {
      renderTreeLayout(svgSel, g, data, W, H);
    } else {
      renderForceLayout(svgSel, g, data, W, H);
    }
  }

  /* ── Force layout ───────────────────────────────────────────────────────── */
  function renderForceLayout(svgSel, g, data, W, H) {
    const NW = 144, NH = 44;

    // Normalise edge source/target to IDs for d3
    const links = data.edges.map(e => ({
      source: edgeId(e, 'source'),
      target: edgeId(e, 'target'),
      type:   e.type || e.dep_type || 'default',
    }));

    const nodesCopy = data.nodes.map(n => ({ ...n }));

    simulation = d3.forceSimulation(nodesCopy)
      .force('link',      d3.forceLink(links).id(d => d.id).distance(120))
      .force('charge',    d3.forceManyBody().strength(-300))
      .force('collision', d3.forceCollide().radius(80))
      .force('center',    d3.forceCenter(W / 2, H / 2));

    // Links
    const linkSel = g.append('g').selectAll('line')
      .data(links).join('line')
      .attr('stroke',         d => EDGE_COLORS[d.type] || EDGE_COLOR_DEFAULT)
      .attr('stroke-width',   1.5)
      .attr('stroke-opacity', 0.75)
      .attr('marker-end',     d => `url(#arr-${(d.type || 'default').replace(/[^a-z0-9]/g, '-')})`);

    // Node groups
    const nodeSel = g.append('g').selectAll('g')
      .data(nodesCopy).join('g')
      .attr('class', 'graph-node')
      .style('cursor', 'pointer')
      .call(d3.drag()
        .on('start', (ev, d) => { if (!ev.active) simulation.alphaTarget(0.3).restart(); d.fx = d.x; d.fy = d.y; })
        .on('drag',  (ev, d) => { d.fx = ev.x; d.fy = ev.y; })
        .on('end',   (ev, d) => { if (!ev.active) simulation.alphaTarget(0); d.fx = null; d.fy = null; }))
      .on('click',   (ev, d) => { ev.stopPropagation(); showInfoPanel(d); })
      .on('dblclick',(ev, d) => { ev.stopPropagation(); Router.navigate(`/tasks/${encodeURIComponent(d.id)}`); });

    attachNodeShapes(nodeSel, data.center, NW, NH);

    simulation.on('tick', () => {
      linkSel
        .attr('x1', d => d.source.x).attr('y1', d => d.source.y)
        .attr('x2', d => d.target.x).attr('y2', d => d.target.y);
      nodeSel.attr('transform', d => `translate(${d.x},${d.y})`);
    });

    svgSel.on('click', () => hideInfoPanel());
  }

  /* ── Tree layout ────────────────────────────────────────────────────────── */
  function renderTreeLayout(svgSel, g, data, W, H) {
    const NW = 144, NH = 44;
    const center = data.center;
    const nodeMap = new Map(data.nodes.map(n => [n.id, n]));

    // Build child → parent adjacency from edges
    const childrenOf = new Map(data.nodes.map(n => [n.id, []]));
    data.edges.forEach(e => {
      const src = edgeId(e, 'source');
      const tgt = edgeId(e, 'target');
      if (childrenOf.has(src)) childrenOf.get(src).push(tgt);
    });

    function makeTree(id, seen = new Set()) {
      if (seen.has(id)) return null;
      seen.add(id);
      const n = nodeMap.get(id);
      if (!n) return null;
      const ch = (childrenOf.get(id) || []).map(c => makeTree(c, seen)).filter(Boolean);
      return { ...n, children: ch.length ? ch : undefined };
    }

    const hier = makeTree(center);
    if (!hier) { renderForceLayout(svgSel, g, data, W, H); return; }

    const root = d3.hierarchy(hier);
    d3.tree().nodeSize([NW + 16, NH + 54])(root);

    const ns = root.descendants();
    const dx = W / 2 - d3.mean(ns, d => d.x);
    const dy = NH / 2 + 40 - d3.min(ns, d => d.y);

    // Edges
    g.append('g').selectAll('path').data(root.links()).join('path')
      .attr('fill', 'none')
      .attr('stroke', EDGE_COLORS['parent-child'])
      .attr('stroke-width', 1.5)
      .attr('d', d3.linkVertical().x(d => d.x + dx).y(d => d.y + dy));

    // Nodes
    const nodeSel = g.append('g').selectAll('g').data(ns).join('g')
      .attr('class', 'graph-node')
      .attr('transform', d => `translate(${d.x + dx},${d.y + dy})`)
      .style('cursor', 'pointer')
      .on('click',    (ev, d) => { ev.stopPropagation(); showInfoPanel(d.data); })
      .on('dblclick', (ev, d) => { ev.stopPropagation(); Router.navigate(`/tasks/${encodeURIComponent(d.data.id)}`); });

    attachNodeShapes(nodeSel, center, NW, NH, true /* tree mode: use d.data */);

    svgSel.on('click', () => hideInfoPanel());
  }

  /* ── Shared node shape renderer ─────────────────────────────────────────── */
  function attachNodeShapes(sel, centerId, NW, NH, treeMode = false) {
    const D = d => treeMode ? d.data : d;

    sel.append('rect')
      .attr('x', -NW / 2).attr('y', -NH / 2)
      .attr('width', NW).attr('height', NH).attr('rx', 2)
      .attr('fill',         d => D(d).id === centerId ? '#162816' : '#0d150d')
      .attr('stroke',       d => STATUS_COLORS[D(d).status] || STATUS_COLORS.unknown)
      .attr('stroke-width', d => D(d).id === centerId ? 2.5 : 1.5);

    // Status icon
    sel.append('text')
      .attr('x', -NW / 2 + 7).attr('y', -7)
      .attr('fill', d => STATUS_COLORS[D(d).status] || STATUS_COLORS.unknown)
      .attr('font-size', '10px').attr('font-family', 'monospace')
      .text(d => STATUS_ICONS[D(d).status] || STATUS_ICONS.unknown);

    // ID (orange)
    sel.append('text')
      .attr('x', -NW / 2 + 20).attr('y', -7)
      .attr('fill', '#FF6B00')
      .attr('font-size', '10px').attr('font-family', 'monospace').attr('font-weight', 'bold')
      .text(d => {
        const id = D(d).id;
        return id.length > 14 ? '…' + id.slice(-13) : id;
      });

    // Priority badge (right edge)
    sel.append('text')
      .attr('x', NW / 2 - 5).attr('y', -7)
      .attr('text-anchor', 'end')
      .attr('fill', '#4A7050').attr('font-size', '9px').attr('font-family', 'monospace')
      .text(d => D(d).priority != null ? `P${D(d).priority}` : '');

    // Title (white, truncated)
    sel.append('text')
      .attr('x', -NW / 2 + 7).attr('y', 9)
      .attr('fill', '#E8FFE8').attr('font-size', '9px').attr('font-family', 'monospace')
      .text(d => {
        const t = D(d).title || '';
        return t.length > 20 ? t.slice(0, 19) + '…' : t;
      });

    // Type label (bottom right, dim)
    sel.append('text')
      .attr('x', NW / 2 - 5).attr('y', 9)
      .attr('text-anchor', 'end')
      .attr('fill', '#2A5030').attr('font-size', '8px').attr('font-family', 'monospace')
      .text(d => {
        const tp = D(d).type || D(d).issue_type || '';
        return tp.length > 6 ? tp.slice(0, 5) + '…' : tp;
      });
  }

  /* ── Info panel ─────────────────────────────────────────────────────────── */
  function showInfoPanel(node) {
    const panel = document.getElementById('graph-info-panel');
    if (!panel) return;
    const sc = STATUS_COLORS[node.status] || STATUS_COLORS.unknown;
    const si = STATUS_ICONS[node.status]  || STATUS_ICONS.unknown;
    panel.innerHTML = `
      <div class="info-row">
        <span class="info-status" style="color:${sc}">${si} ${node.status || 'unknown'}</span>
        <span class="info-id">${escHtml(node.id)}</span>
        ${node.priority != null ? `<span class="badge-priority p${node.priority}">P${node.priority}</span>` : ''}
        ${node.type || node.issue_type ? `<span class="issue-type-badge">${node.type || node.issue_type}</span>` : ''}
        <a class="btn btn-xs" href="#/tasks/${encodeURIComponent(node.id)}">Open →</a>
      </div>
      <div class="info-title">${escHtml(node.title || node.id)}</div>`;
    panel.style.display = 'block';
  }

  function hideInfoPanel() {
    const p = document.getElementById('graph-info-panel');
    if (p) p.style.display = 'none';
  }

  /* ── Zoom / fullscreen helpers ──────────────────────────────────────────── */
  function resetZoom() {
    const svgEl = document.getElementById('graph-svg');
    if (svgEl && window.d3 && zoomBehavior) {
      d3.select(svgEl).transition().duration(300).call(zoomBehavior.transform, d3.zoomIdentity);
    }
  }

  function toggleFullscreen() {
    const c = document.getElementById('graph-container');
    if (!c) return;
    if (!document.fullscreenElement) c.requestFullscreen?.();
    else document.exitFullscreen?.();
  }

  /* ── Status message helper ──────────────────────────────────────────────── */
  function setStatus(msg, isError = false) {
    const el = document.getElementById('graph-status');
    if (!el) return;
    el.textContent = msg;
    el.style.color = isError ? 'var(--nerv-red)' : 'var(--text-muted)';
    el.style.display = msg ? 'flex' : 'none';
  }

  /* ── Utility ────────────────────────────────────────────────────────────── */
  function escHtml(s) {
    return String(s)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  return { render };
})();
