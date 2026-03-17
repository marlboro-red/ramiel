/**
 * Main app: hash-based router + initialization.
 * Routes:
 *   /#/tasks              → TaskListView
 *   /#/tasks?status=...   → TaskListView with status filter
 *   /#/tasks?q=...        → TaskListView with search results
 *   /#/tasks/:id          → TaskDetailView
 *   /#/graph              → GraphView (full project graph)
 *   /#/graph/:id          → GraphView (centered on task)
 *   /#/dashboard          → DashboardView
 *   /#/velocity           → VelocityView
 *   /#/query              → QueryView
 */

// Simple event bus for live WebSocket updates
const LiveUpdateBus = (() => {
  const listeners = [];
  function subscribe(fn) { listeners.push(fn); }
  function unsubscribe(fn) { const i = listeners.indexOf(fn); if (i >= 0) listeners.splice(i, 1); }
  function dispatch(msg) { listeners.forEach(fn => fn(msg)); }
  return { subscribe, unsubscribe, dispatch };
})();
window.LiveUpdateBus = LiveUpdateBus;

const Router = (() => {
  function getPath() {
    const hash = window.location.hash || '#/tasks';
    // strip leading #
    const withoutHash = hash.startsWith('#') ? hash.slice(1) : hash;
    // separate path and query string
    const qIdx = withoutHash.indexOf('?');
    const path = qIdx >= 0 ? withoutHash.slice(0, qIdx) : withoutHash;
    const search = qIdx >= 0 ? withoutHash.slice(qIdx + 1) : '';
    return { path, params: new URLSearchParams(search) };
  }

  function navigate(to) {
    window.location.hash = '#' + to;
  }

  function route() {
    const { path, params } = getPath();
    const container = document.getElementById('app-view');
    if (!container) return;

    // Update active nav links
    document.querySelectorAll('#navbar nav a[data-route]').forEach((a) => {
      const r = a.dataset.route;
      a.classList.toggle('active', path.startsWith(r));
    });

    // /tasks/:id
    const taskDetailMatch = path.match(/^\/tasks\/(.+)$/);
    if (taskDetailMatch) {
      const id = decodeURIComponent(taskDetailMatch[1]);
      TaskDetailView.render(container, id);
      return;
    }

    // /tasks
    if (path === '/tasks' || path === '/tasks/') {
      TaskListView.render(container, params);
      return;
    }

    // /graph/:id
    const graphDetailMatch = path.match(/^\/graph\/(.+)$/);
    if (graphDetailMatch) {
      const id = decodeURIComponent(graphDetailMatch[1]);
      GraphView.render(container, id);
      return;
    }

    // /graph
    if (path === '/graph' || path === '/graph/') {
      GraphView.render(container, null);
      return;
    }

    // /dashboard
    if (path === '/dashboard') {
      DashboardView.render(container);
      return;
    }

    // /velocity
    if (path === '/velocity') {
      VelocityView.render(container);
      return;
    }

    // /critical-path
    if (path === '/critical-path') {
      CriticalPathView.render(container);
      return;
    }

    // /query
    if (path === '/query') {
      QueryView.render(container);
      return;
    }

    // default → tasks
    TaskListView.render(container, params);
  }

  function init() {
    window.addEventListener('hashchange', route);
    GlobalSearch.init();
    LiveUpdates.init();
    route();
  }

  return { navigate, init, route };
})();

// Boot
document.addEventListener('DOMContentLoaded', () => {
  Router.init();
});
