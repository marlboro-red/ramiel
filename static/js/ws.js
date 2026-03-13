/**
 * WebSocket live-update client.
 * Connects to /ws, reconnects with exponential back-off.
 * Falls back to 30s HTTP polling when WebSocket is unavailable.
 * Dispatches parsed messages to window.LiveUpdateBus.
 */
const LiveUpdates = (() => {
  let ws = null;
  let reconnectDelay = 1000;
  let staleTimer = null;
  let pollTimer = null;
  let lastMessageAt = Date.now();
  let connected = false;

  function setStatus(status) {
    const dot = document.getElementById('ws-status');
    if (!dot) return;
    dot.className = 'ws-dot ws-' + status;
    dot.title = { connected: 'Live', reconnecting: 'Reconnecting...', disconnected: 'Disconnected' }[status] || status;
  }

  function showStaleBanner(show) {
    let banner = document.getElementById('stale-banner');
    if (show && !banner) {
      banner = document.createElement('div');
      banner.id = 'stale-banner';
      banner.className = 'stale-banner';
      banner.textContent = 'WARNING: Data may be stale — connection lost';
      document.body.prepend(banner);
    } else if (!show && banner) {
      banner.remove();
    }
  }

  // Fallback: poll every 30s when WebSocket is unavailable
  function startFallbackPoll() {
    if (pollTimer) return;
    pollTimer = setInterval(() => {
      if (!connected) {
        handleUpdate({ type: 'poll_refresh' });
      }
    }, 30000);
  }

  function stopFallbackPoll() {
    if (pollTimer) { clearInterval(pollTimer); pollTimer = null; }
  }

  function connect() {
    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    const url = proto + '//' + window.location.host + '/ws';
    ws = new WebSocket(url);
    setStatus('reconnecting');

    ws.onopen = () => {
      connected = true;
      setStatus('connected');
      reconnectDelay = 1000;
      lastMessageAt = Date.now();
      showStaleBanner(false);
      stopFallbackPoll();
      clearInterval(staleTimer);
      staleTimer = setInterval(() => {
        if (Date.now() - lastMessageAt > 60000) showStaleBanner(true);
      }, 10000);
    };

    ws.onmessage = (event) => {
      lastMessageAt = Date.now();
      showStaleBanner(false);
      try {
        const msg = JSON.parse(event.data);
        handleUpdate(msg);
      } catch (e) {}
    };

    ws.onclose = () => {
      connected = false;
      setStatus('disconnected');
      clearInterval(staleTimer);
      startFallbackPoll();
      setTimeout(connect, reconnectDelay);
      reconnectDelay = Math.min(reconnectDelay * 2, 30000);
    };

    ws.onerror = () => {
      ws.close();
    };
  }

  function handleUpdate(msg) {
    if (window.LiveUpdateBus) {
      window.LiveUpdateBus.dispatch(msg);
    }
  }

  function init() {
    connect();
  }

  return { init };
})();
