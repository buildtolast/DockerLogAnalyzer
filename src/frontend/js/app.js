// === Main App Logic ===
var App = (function() {

  // Theme management
  var THEMES = ['default', 'vs-dark', 'high-contrast'];
  var THEME_LABELS = { 'default': 'GitHub Dark', 'vs-dark': 'VS Dark', 'high-contrast': 'High Contrast' };
  var currentThemeIdx = 0;

  // Source exclusion state
  var excludedSources = JSON.parse(localStorage.getItem('dla_excluded_sources') || '[]');

  // Container health cache
  var containerHealth = {};

  function init() {
    // View switching
    State.on('viewChanged', function(view) {
      switchView(view);
    });

    // Search results
    State.on('searchResultsChanged', function(results) {
      if (State.state.currentView === 'search') {
        Logs.renderTable(results);
      }
    });

    // New logs for stream
    State.on('newLogs', function(entries) {
      if (State.state.currentView === 'stream') {
        // Filter out excluded sources for stream
        var filtered = filterByExcludedSources(entries);
        if (filtered.length > 0) {
          Stream.appendEntries(filtered);
        }
      }
      // Update rate indicator
      updateRateDisplay();
    });

    // Analytics update — filter by excluded sources
    State.on('analyticsChanged', function(snapshots) {
      if (State.state.currentView === 'analytics') {
        var filtered = filterSnapshotsByExcludedSources(snapshots);
        Analytics.render(filtered);
      }
    });

    // Log selected → show panel
    State.on('logSelected', function(entry) {
      Panel.render(entry);
      // Re-render table to update selected row
      if (State.state.currentView === 'search' && State.state.searchResults) {
        Logs.renderTable(State.state.searchResults);
      }
    });

    // Panel closed
    State.on('panelClosed', function() {
      Panel.render(null);
      if (State.state.currentView === 'search' && State.state.searchResults) {
        Logs.renderTable(State.state.searchResults);
      }
    });

    // Connection status
    State.on('connectionChanged', function(connected) {
      var dot = document.getElementById('connection-status');
      if (dot) {
        dot.className = 'connection-dot ' + (connected ? 'connected' : 'disconnected');
        dot.title = connected ? 'Connected' : 'Disconnected';
      }
    });

    // Sources changed → update source chips in filter bar
    State.on('sourcesChanged', function(sources) {
      renderSourceChips(sources);
    });

    // Total logs changed
    State.on('totalLogsChanged', function(n) {
      var el = document.getElementById('total-count');
      if (el) el.textContent = Utils.formatNumber(n);
    });

    // Stream paused state
    State.on('streamPausedChanged', function(paused) {
      var btn = document.getElementById('stream-toggle');
      if (btn) {
        btn.className = 'stream-btn ' + (paused ? 'paused' : 'playing');
        btn.innerHTML = paused
          ? '<span class="stream-icon">&#9646;&#9646;</span> Paused'
          : '<span class="stream-icon">&#9654;</span> Live';
      }
    });

    // Suppressed patterns changed → re-render search results and analytics
    State.on('suppressedChanged', function() {
      // Re-render search results to hide/show suppressed entries
      if (State.state.currentView === 'search' && State.state.searchResults) {
        Logs.renderTable(State.state.searchResults);
      }
      // Re-render analytics to filter suppressed patterns
      if (State.state.analytics && State.state.analytics.length > 0) {
        Analytics.render(State.state.analytics);
      }
    });

    // Keyboard: Escape to close panel or settings modal
    document.addEventListener('keydown', function(e) {
      if (e.key === 'Escape') {
        var modal = document.getElementById('ai-settings-overlay');
        if (modal && modal.style.display !== 'none') {
          modal.style.display = 'none';
          return;
        }
        if (State.state.panelVisible) {
          State.closePanel();
        }
      }
    });

    // Initialize theme from localStorage
    initTheme();

    // Fetch container health on startup and periodically
    fetchContainerHealth();
    setInterval(fetchContainerHealth, 10000); // every 10s
  }

  function switchView(view) {
    // Deactivate polling views when leaving
    Perf.deactivate();
    Health.deactivate();

    // Toggle view buttons
    var btns = document.querySelectorAll('.view-btn');
    for (var i = 0; i < btns.length; i++) {
      btns[i].classList.toggle('active', btns[i].getAttribute('data-view') === view);
    }

    // Toggle view containers
    var views = document.querySelectorAll('.view');
    for (var j = 0; j < views.length; j++) {
      views[j].classList.toggle('active', views[j].id === 'view-' + view);
    }

    // Hide search bar entirely for perf/health views; show full for search/stream, filter-only for analytics/queries
    var searchBar = document.getElementById('search-bar');
    var searchInputWrap = searchBar ? searchBar.querySelector('.search-input-wrap') : null;
    if (searchBar) {
      searchBar.style.display = (view === 'perf' || view === 'health') ? 'none' : '';
    }
    if (searchInputWrap) {
      searchInputWrap.style.display = (view === 'search' || view === 'stream') ? '' : 'none';
    }

    // Load data for the active view
    if (view === 'search') {
      Search.execute();
    } else if (view === 'analytics') {
      fetchAnalytics();
    } else if (view === 'queries') {
      Queries.fetchAndRender();
    } else if (view === 'perf') {
      Perf.activate();
    } else if (view === 'health') {
      Health.activate();
    }
  }

  function fetchAnalytics() {
    var t0 = performance.now();
    var xhr = new XMLHttpRequest();
    xhr.open('GET', '/api/analytics', true);
    xhr.onload = function() {
      Perf.recordXhr('Analytics', performance.now() - t0);
      if (this.status === 200) {
        try {
          var data = JSON.parse(this.responseText);
          State.setAnalytics(data);
        } catch (e) { console.error('Analytics parse error:', e); }
      }
    };
    xhr.send();
  }

  function forceRefreshAnalytics() {
    State.resetAnalyticsCache();
    fetchAnalytics();
    // Also refresh timeline
    Analytics.fetchAndRenderTimeline();
  }

  // === Source Chips (in filter bar) ===

  function renderSourceChips(sources) {
    var bar = document.getElementById('source-filter-bar');
    var container = document.getElementById('source-toggles');
    if (!bar || !container) return;

    if (!sources || sources.length === 0) {
      bar.style.display = 'none';
      return;
    }

    bar.style.display = '';

    var html = '';
    for (var i = 0; i < sources.length; i++) {
      var s = typeof sources[i] === 'string' ? sources[i] : sources[i].name;
      var color = Utils.sourceColor(s);
      var isExcluded = excludedSources.indexOf(s) >= 0;
      var chipClass = 'source-chip' + (isExcluded ? ' excluded' : '');
      var escapedName = Utils.escapeHtml(s).replace(/'/g, "\\'");

      html += '<span class="' + chipClass + '" style="color:' + color + ';" ';
      html += 'onclick="App.excludeSource(\'' + escapedName + '\')" ';
      html += 'title="' + (isExcluded ? 'Click to include' : 'Click to exclude') + '">';
      html += '<span class="source-chip-dot" style="background:' + color + ';"></span>';
      html += Utils.escapeHtml(s);
      html += '</span>';
    }

    container.innerHTML = html;
  }

  function formatUptime(secs) {
    if (secs < 60) return secs + ' seconds';
    if (secs < 3600) return Math.floor(secs / 60) + ' minutes';
    if (secs < 86400) return Math.floor(secs / 3600) + 'h ' + Math.floor((secs % 3600) / 60) + 'm';
    return Math.floor(secs / 86400) + 'd ' + Math.floor((secs % 86400) / 3600) + 'h';
  }

  function formatUptimeShort(secs) {
    if (secs < 60) return secs + 's';
    if (secs < 3600) return Math.floor(secs / 60) + 'm';
    if (secs < 86400) return Math.floor(secs / 3600) + 'h';
    return Math.floor(secs / 86400) + 'd';
  }

  function fetchContainerHealth() {
    var xhr = new XMLHttpRequest();
    xhr.open('GET', '/api/container-health', true);
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var data = JSON.parse(this.responseText);
          containerHealth = {};
          if (Array.isArray(data)) {
            for (var i = 0; i < data.length; i++) {
              containerHealth[data[i].name] = data[i];
            }
          }
          // Re-render source chips
          if (State.state.sources && State.state.sources.length > 0) {
            renderSourceChips(State.state.sources);
          }
        } catch (e) { console.error('Container health parse error:', e); }
      }
    };
    xhr.send();
  }

  function excludeSource(source) {
    var idx = excludedSources.indexOf(source);
    if (idx >= 0) {
      excludedSources.splice(idx, 1);
    } else {
      excludedSources.push(source);
    }
    localStorage.setItem('dla_excluded_sources', JSON.stringify(excludedSources));
    renderSourceChips(State.state.sources);
    sendContainerFilter();

    // Invalidate summary cache so it re-fetches with new source set
    Logs.invalidateSummary();

    // Re-execute search/analytics for current view
    if (State.state.currentView === 'search') {
      State.state.searchPage = 1;
      Search.execute();
    }
    if (State.state.analytics && State.state.analytics.length > 0) {
      var filtered = filterSnapshotsByExcludedSources(State.state.analytics);
      Analytics.render(filtered);
    }
  }

  function sendContainerFilter() {
    // Send the list of included containers to the backend
    var allSources = State.state.sources;
    var included = [];
    for (var i = 0; i < allSources.length; i++) {
      var s = typeof allSources[i] === 'string' ? allSources[i] : allSources[i].name;
      if (excludedSources.indexOf(s) < 0) {
        included.push(s);
      }
    }

    // Only send if we have some exclusions, otherwise clear the filter
    var payload = excludedSources.length > 0 ? { containers: included } : { containers: [] };

    var xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/containers', true);
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.send(JSON.stringify(payload));
  }

  function filterByExcludedSources(entries) {
    if (excludedSources.length === 0) return entries;
    return entries.filter(function(e) {
      return excludedSources.indexOf(e.source) < 0;
    });
  }

  function filterSnapshotsByExcludedSources(snapshots) {
    if (!snapshots || excludedSources.length === 0) return snapshots;
    return snapshots.filter(function(s) {
      return excludedSources.indexOf(s.source) < 0;
    });
  }

  function isSourceExcluded(source) {
    return excludedSources.indexOf(source) >= 0;
  }

  // === Theme Management ===

  function initTheme() {
    var saved = localStorage.getItem('dla_theme') || 'default';
    currentThemeIdx = THEMES.indexOf(saved);
    if (currentThemeIdx < 0) currentThemeIdx = 0;
    applyTheme(THEMES[currentThemeIdx]);
  }

  function applyTheme(theme) {
    if (theme === 'default') {
      document.documentElement.removeAttribute('data-theme');
    } else {
      document.documentElement.setAttribute('data-theme', theme);
    }
    // Update theme button tooltip
    var btn = document.getElementById('theme-toggle');
    if (btn) {
      btn.title = 'Theme: ' + THEME_LABELS[theme] + ' (click to switch)';
    }
  }

  function cycleTheme() {
    currentThemeIdx = (currentThemeIdx + 1) % THEMES.length;
    var theme = THEMES[currentThemeIdx];
    localStorage.setItem('dla_theme', theme);
    applyTheme(theme);
  }

  // Rate tracking
  var rateCounter = 0;
  var lastRateUpdate = Date.now();

  function updateRateDisplay() {
    rateCounter++;
    var now = Date.now();
    var elapsed = (now - lastRateUpdate) / 1000;
    if (elapsed >= 2) {
      var rate = rateCounter / elapsed;
      State.setLogRate(rate);
      var el = document.getElementById('log-rate');
      if (el) el.textContent = Utils.formatRate(rate);
      rateCounter = 0;
      lastRateUpdate = now;
    }
  }

  function getExcludedSources() {
    return excludedSources.slice(); // return a copy
  }

  // === AI Model Selection ===

  function changeModel(modelId) {
    var xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/ai-model', true);
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.onload = function() {
      if (this.status === 200) {
        Perf.fetchAiUsage();
      } else {
        console.error('Failed to change model:', this.responseText);
      }
    };
    xhr.send(JSON.stringify({ model: modelId }));
  }

  // === AI Settings Modal ===

  function openAiSettings() {
    var overlay = document.getElementById('ai-settings-overlay');
    if (overlay) overlay.style.display = '';
    // Sync modal state with latest data
    updateAiSettingsModal();
  }

  function closeAiSettings(e) {
    if (e && e.target !== e.currentTarget) return;
    var overlay = document.getElementById('ai-settings-overlay');
    if (overlay) overlay.style.display = 'none';
  }

  function updateAiSettingsModal() {
    var data = State.state.aiUsage;
    if (!data || !data.key_status) return;
    var ks = data.key_status;

    // AI toggle button
    var aiBtn = document.getElementById('ai-toggle-btn');
    var aiLabel = document.getElementById('ai-toggle-label');
    if (aiBtn) {
      aiBtn.className = 'toggle-btn' + (ks.enabled ? ' on' : '');
      if (aiLabel) aiLabel.textContent = ks.enabled ? 'Enabled' : 'Disabled';
    }

    // Smart mode toggle
    var smartBtn = document.getElementById('smart-mode-btn');
    var smartLabel = document.getElementById('smart-mode-label');
    if (smartBtn) {
      smartBtn.className = 'toggle-btn' + (ks.smart_mode ? ' on' : '');
      if (smartLabel) smartLabel.textContent = ks.smart_mode ? 'Enabled' : 'Disabled';
    }

    // Key source badge
    var srcBadge = document.getElementById('ai-key-source');
    if (srcBadge) {
      srcBadge.textContent = ks.source;
      srcBadge.className = 'setting-badge ' + ks.source;
    }

    // Masked key display
    var maskedEl = document.getElementById('ai-key-masked');
    if (maskedEl) {
      maskedEl.textContent = ks.masked_key ? 'Current key: ' + ks.masked_key : 'No API key configured';
    }

    // Model selector in settings
    var modelSelect = document.getElementById('ai-settings-model');
    if (modelSelect && data.available_models) {
      var currentModel = data.current_model || '';
      var html = '';
      for (var i = 0; i < data.available_models.length; i++) {
        var m = data.available_models[i];
        var sel = (m.id === currentModel) ? ' selected' : '';
        html += '<option value="' + Utils.escapeHtml(m.id) + '"' + sel + '>'
          + Utils.escapeHtml(m.name) + ' ($' + m.input_price + '/$' + m.output_price + ' per MTok)'
          + '</option>';
      }
      modelSelect.innerHTML = html;
    }
  }

  function updateAiKeyIndicator(data) {
    var btn = document.getElementById('ai-key-btn');
    var dot = document.getElementById('ai-key-status-dot');
    if (!btn || !dot || !data || !data.key_status) return;
    var ks = data.key_status;

    if (ks.enabled && ks.configured) {
      btn.classList.add('active');
      btn.title = 'AI: Active (' + ks.source + ' key)';
      dot.className = 'ai-key-dot ' + (ks.source === 'user' ? 'user-key' : 'active');
    } else if (ks.configured && !ks.enabled) {
      btn.classList.remove('active');
      btn.title = 'AI: Disabled (key configured)';
      dot.className = 'ai-key-dot inactive';
    } else {
      btn.classList.remove('active');
      btn.title = 'AI: No key configured — click to set up';
      dot.className = 'ai-key-dot inactive';
    }
  }

  function toggleAi() {
    var data = State.state.aiUsage;
    var newEnabled = !(data && data.key_status && data.key_status.enabled);
    var xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/ai-toggle', true);
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.onload = function() {
      if (this.status === 200) Perf.fetchAiUsage();
    };
    xhr.send(JSON.stringify({ enabled: newEnabled }));
  }

  function toggleSmartMode() {
    var data = State.state.aiUsage;
    var newSmart = !(data && data.key_status && data.key_status.smart_mode);
    var xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/ai-toggle', true);
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.onload = function() {
      if (this.status === 200) Perf.fetchAiUsage();
    };
    xhr.send(JSON.stringify({ smart_mode: newSmart }));
  }

  function saveApiKey() {
    var input = document.getElementById('ai-key-input');
    if (!input || !input.value.trim()) return;
    var xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/ai-key', true);
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.onload = function() {
      if (this.status === 200) {
        input.value = '';
        Perf.fetchAiUsage();
      }
    };
    xhr.send(JSON.stringify({ api_key: input.value.trim() }));
  }

  function clearApiKey() {
    var xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/ai-key', true);
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.onload = function() {
      if (this.status === 200) Perf.fetchAiUsage();
    };
    xhr.send(JSON.stringify({ api_key: null }));
  }

  // === Summary Caching ===

  // Cache: key = "from|to|sources|query", value = { text, timestamp, suppressed: [...] }
  var summaryCache = {};

  function getSummaryCacheKey(from, to, sources, query) {
    var s = (sources || []).slice().sort().join(',');
    return from + '|' + to + '|' + s + '|' + (query || '');
  }

  function getCachedSummary(from, to, sources, query) {
    var key = getSummaryCacheKey(from, to, sources, query);
    return summaryCache[key] || null;
  }

  function setCachedSummary(from, to, sources, query, summaryText, suppressed) {
    var key = getSummaryCacheKey(from, to, sources, query);
    summaryCache[key] = {
      text: summaryText,
      timestamp: Date.now(),
      suppressed: (suppressed || []).slice(),
    };
    // Limit cache size
    var keys = Object.keys(summaryCache);
    if (keys.length > 20) {
      // Remove oldest
      var oldest = keys[0], oldestTime = summaryCache[keys[0]].timestamp;
      for (var i = 1; i < keys.length; i++) {
        if (summaryCache[keys[i]].timestamp < oldestTime) {
          oldest = keys[i];
          oldestTime = summaryCache[keys[i]].timestamp;
        }
      }
      delete summaryCache[oldest];
    }
  }

  // Check if suppressed patterns changed relative to cached version
  function shouldRefetchSummary(cached, currentSuppressed) {
    if (!cached) return true;
    // If patterns were ADDED (more suppression), we can rephrase client-side (strip lines)
    // If patterns were REMOVED (less suppression), we need a new API call
    var cachedSet = {};
    for (var i = 0; i < cached.suppressed.length; i++) cachedSet[cached.suppressed[i]] = true;
    for (var j = 0; j < currentSuppressed.length; j++) {
      // New suppression that wasn't in cache — can handle client-side
    }
    // Check if any previously-suppressed pattern was UN-suppressed
    for (var k = 0; k < cached.suppressed.length; k++) {
      if (currentSuppressed.indexOf(cached.suppressed[k]) < 0) {
        return true; // Pattern was un-suppressed — need fresh summary
      }
    }
    return false; // All changes are additive suppressions — use cache
  }

  // === App Title (dynamic from config) ===

  function fetchAppConfig() {
    var xhr = new XMLHttpRequest();
    xhr.open('GET', '/api/config', true);
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var cfg = JSON.parse(this.responseText);
          if (cfg.app_title) {
            var titleEl = document.getElementById('app-title');
            if (titleEl) titleEl.textContent = cfg.app_title;
            document.title = cfg.app_title;
          }
        } catch (e) { /* ignore */ }
      }
    };
    xhr.send();
  }

  return {
    init: init,
    switchView: switchView,
    fetchAnalytics: fetchAnalytics,
    excludeSource: excludeSource,
    isSourceExcluded: isSourceExcluded,
    getExcludedSources: getExcludedSources,
    cycleTheme: cycleTheme,
    forceRefreshAnalytics: forceRefreshAnalytics,
    changeModel: changeModel,
    fetchAppConfig: fetchAppConfig,
    openAiSettings: openAiSettings,
    closeAiSettings: closeAiSettings,
    toggleAi: toggleAi,
    toggleSmartMode: toggleSmartMode,
    saveApiKey: saveApiKey,
    clearApiKey: clearApiKey,
    updateAiKeyIndicator: updateAiKeyIndicator,
    updateAiSettingsModal: updateAiSettingsModal,
    getCachedSummary: getCachedSummary,
    setCachedSummary: setCachedSummary,
    shouldRefetchSummary: shouldRefetchSummary,
  };
})();
