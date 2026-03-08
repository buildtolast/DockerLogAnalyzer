// === Global State & Event System ===
var State = (function() {
  var listeners = {};
  var state = {
    // Connection
    connected: false,
    // Views
    currentView: localStorage.getItem('dla_view') || 'search',
    // Search
    searchQuery: '',
    searchLevel: '',
    searchSource: '',
    searchTimeRange: '1h',
    searchResults: null,
    searchPage: 1,
    // Logs
    logs: [],
    // Stream
    streamPaused: false,
    streamBuffer: [],
    streamMaxLines: 1000,
    // Analytics
    analytics: {},
    // Sources
    sources: [],
    // Panel
    selectedLog: null,
    panelVisible: false,
    panelWidth: parseInt(localStorage.getItem('dla_panel_w')) || 380,
    // Config
    aiAvailable: false,
    totalLogs: 0,
    logRate: 0,
    // Container filter
    containers: [],
    // Suppressed insight patterns — reset on start unless persist preference is on
    suppressPersist: localStorage.getItem('dla_suppress_persist') === 'true',
    suppressed: (localStorage.getItem('dla_suppress_persist') === 'true')
      ? JSON.parse(localStorage.getItem('dla_suppressed') || '[]')
      : [],
    // Performance metrics
    perfMetrics: null,
    // AI API usage
    aiUsage: null,
  };

  function on(event, callback) {
    if (!listeners[event]) listeners[event] = [];
    listeners[event].push(callback);
  }

  function off(event, callback) {
    if (!listeners[event]) return;
    listeners[event] = listeners[event].filter(function(cb) { return cb !== callback; });
  }

  function emit(event, data) {
    if (!listeners[event]) return;
    for (var i = 0; i < listeners[event].length; i++) {
      try { listeners[event][i](data); } catch(e) { console.error('Event handler error:', event, e); }
    }
  }

  function setConnected(val) {
    state.connected = val;
    emit('connectionChanged', val);
  }

  function setView(view) {
    state.currentView = view;
    localStorage.setItem('dla_view', view);
    emit('viewChanged', view);
  }

  function setSearchResults(results) {
    state.searchResults = results;
    emit('searchResultsChanged', results);
  }

  function addStreamEntries(entries) {
    if (state.streamPaused) {
      // Buffer while paused
      state.streamBuffer = state.streamBuffer.concat(entries);
      if (state.streamBuffer.length > state.streamMaxLines) {
        state.streamBuffer = state.streamBuffer.slice(-state.streamMaxLines);
      }
      emit('streamBuffered', state.streamBuffer.length);
      return;
    }
    state.logs = state.logs.concat(entries);
    if (state.logs.length > state.streamMaxLines) {
      state.logs = state.logs.slice(-state.streamMaxLines);
    }
    emit('newLogs', entries);
  }

  function flushStreamBuffer() {
    if (state.streamBuffer.length > 0) {
      state.logs = state.logs.concat(state.streamBuffer);
      if (state.logs.length > state.streamMaxLines) {
        state.logs = state.logs.slice(-state.streamMaxLines);
      }
      var flushed = state.streamBuffer;
      state.streamBuffer = [];
      emit('newLogs', flushed);
    }
  }

  function setStreamPaused(paused) {
    state.streamPaused = paused;
    if (!paused) flushStreamBuffer();
    emit('streamPausedChanged', paused);
  }

  var analyticsThrottleTimer = null;
  var pendingAnalytics = null;

  function setAnalytics(data) {
    // Skip if data is identical (prevents visual flash from redundant WS updates)
    var newKey = analyticsFingerprint(data);
    var oldKey = analyticsFingerprint(state.analytics);
    if (newKey === oldKey && state.analytics && (Array.isArray(state.analytics) ? state.analytics.length > 0 : true)) {
      return; // no change
    }

    // Throttle re-renders: max once per 3s for WS-driven updates
    if (analyticsThrottleTimer) {
      pendingAnalytics = data;
      return;
    }

    state.analytics = data;
    emit('analyticsChanged', data);

    analyticsThrottleTimer = setTimeout(function() {
      analyticsThrottleTimer = null;
      if (pendingAnalytics) {
        var pd = pendingAnalytics;
        pendingAnalytics = null;
        setAnalytics(pd);
      }
    }, 3000);
  }

  function analyticsFingerprint(data) {
    if (!data) return '';
    var arr = Array.isArray(data) ? data : [data];
    var parts = [];
    for (var i = 0; i < arr.length; i++) {
      var s = arr[i];
      parts.push((s.source || '') + ':' + (s.error_count || 0) + ':' + (s.warn_count || 0) + ':' + (s.total_count || 0));
    }
    parts.sort();
    return parts.join('|');
  }

  function setSources(sources) {
    state.sources = sources;
    emit('sourcesChanged', sources);
  }

  function selectLog(entry) {
    state.selectedLog = entry;
    state.panelVisible = !!entry;
    emit('logSelected', entry);
  }

  function closePanel() {
    state.selectedLog = null;
    state.panelVisible = false;
    emit('panelClosed');
  }

  function setPanelWidth(w) {
    state.panelWidth = w;
    localStorage.setItem('dla_panel_w', w);
    emit('panelResized', w);
  }

  function setTotalLogs(n) {
    state.totalLogs = n;
    emit('totalLogsChanged', n);
  }

  function setLogRate(r) {
    state.logRate = r;
    emit('logRateChanged', r);
  }

  function setAiAvailable(val) {
    state.aiAvailable = val;
    emit('aiAvailableChanged', val);
  }

  function setContainers(list) {
    state.containers = list;
    emit('containersChanged', list);
  }

  function setSuppressed(list) {
    state.suppressed = list;
    localStorage.setItem('dla_suppressed', JSON.stringify(list));
    emit('suppressedChanged', list);
  }

  function setSuppressPersist(val) {
    state.suppressPersist = val;
    if (val) {
      localStorage.setItem('dla_suppress_persist', 'true');
    } else {
      localStorage.removeItem('dla_suppress_persist');
    }
    emit('suppressPersistChanged', val);
  }

  function setPerfMetrics(data) {
    state.perfMetrics = data;
    emit('perfMetricsChanged', data);
  }

  function setAiUsage(data) {
    state.aiUsage = data;
    emit('aiUsageChanged', data);
  }

  function resetAnalyticsCache() {
    if (analyticsThrottleTimer) {
      clearTimeout(analyticsThrottleTimer);
      analyticsThrottleTimer = null;
    }
    pendingAnalytics = null;
    state.analytics = []; // clear so fingerprint check won't skip next update
  }

  return {
    state: state,
    on: on,
    off: off,
    emit: emit,
    setConnected: setConnected,
    setView: setView,
    setSearchResults: setSearchResults,
    addStreamEntries: addStreamEntries,
    setStreamPaused: setStreamPaused,
    setAnalytics: setAnalytics,
    setSources: setSources,
    selectLog: selectLog,
    closePanel: closePanel,
    setPanelWidth: setPanelWidth,
    setTotalLogs: setTotalLogs,
    setLogRate: setLogRate,
    setAiAvailable: setAiAvailable,
    setContainers: setContainers,
    setSuppressed: setSuppressed,
    setSuppressPersist: setSuppressPersist,
    setPerfMetrics: setPerfMetrics,
    setAiUsage: setAiUsage,
    resetAnalyticsCache: resetAnalyticsCache,
  };
})();
