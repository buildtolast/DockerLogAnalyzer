// === WebSocket Client ===
var WS = (function() {
  var ws = null;
  var reconnectDelay = 1000;
  var maxReconnectDelay = 30000;
  var reconnectTimer = null;

  function connect() {
    if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) {
      return;
    }

    var protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
    var url = protocol + '//' + location.host + '/ws';

    try {
      ws = new WebSocket(url);
    } catch (e) {
      console.error('WebSocket connection failed:', e);
      scheduleReconnect();
      return;
    }

    ws.onopen = function() {
      console.log('WebSocket connected');
      State.setConnected(true);
      reconnectDelay = 1000; // Reset backoff
    };

    ws.onmessage = function(evt) {
      try {
        var msg = JSON.parse(evt.data);
        handleMessage(msg);
      } catch (e) {
        console.error('WebSocket message parse error:', e);
      }
    };

    ws.onclose = function(evt) {
      console.log('WebSocket closed:', evt.code, evt.reason);
      State.setConnected(false);
      ws = null;
      scheduleReconnect();
    };

    ws.onerror = function(err) {
      console.error('WebSocket error:', err);
    };
  }

  function handleMessage(msg) {
    switch (msg.type) {
      case 'new_logs':
        State.addStreamEntries(msg.entries || []);
        if (msg.entries && msg.entries.length > 0) {
          State.emit('newLogsReceived', msg.entries.length);
        }
        break;

      case 'analytics_update':
        State.setAnalytics(msg.snapshots || []);
        break;

      case 'source_discovered':
        State.emit('sourceDiscovered', { source: msg.source, file_path: msg.file_path });
        break;

      case 'metrics_update':
        State.setPerfMetrics(msg.snapshot || null);
        break;

      case 'connected':
        State.setSources(msg.sources || []);
        State.setTotalLogs(msg.total_logs || 0);
        State.setAiAvailable(msg.ai_available || false);
        break;

      default:
        console.log('Unknown WS message type:', msg.type);
    }
  }

  function scheduleReconnect() {
    if (reconnectTimer) return;
    reconnectTimer = setTimeout(function() {
      reconnectTimer = null;
      reconnectDelay = Math.min(reconnectDelay * 2, maxReconnectDelay);
      connect();
    }, reconnectDelay);
  }

  function disconnect() {
    if (reconnectTimer) {
      clearTimeout(reconnectTimer);
      reconnectTimer = null;
    }
    if (ws) {
      ws.close();
      ws = null;
    }
  }

  return {
    connect: connect,
    disconnect: disconnect,
  };
})();
