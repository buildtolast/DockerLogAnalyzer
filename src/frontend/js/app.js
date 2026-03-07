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

    // Analytics update
    State.on('analyticsChanged', function(snapshots) {
      if (State.state.currentView === 'analytics') {
        Analytics.render(snapshots);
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

    // Sources changed → update source filter dropdown + sources bar
    State.on('sourcesChanged', function(sources) {
      updateSourceFilter(sources);
      renderSourcesBar(sources);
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

    // Keyboard: Escape to close panel
    document.addEventListener('keydown', function(e) {
      if (e.key === 'Escape' && State.state.panelVisible) {
        State.closePanel();
      }
    });

    // Initialize theme from localStorage
    initTheme();

    // Fetch container health on startup and periodically
    fetchContainerHealth();
    setInterval(fetchContainerHealth, 10000); // every 10s
  }

  function switchView(view) {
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

    // Show search bar for both search and stream views
    var searchBar = document.getElementById('search-bar');
    if (searchBar) {
      searchBar.style.display = (view === 'search' || view === 'stream') ? '' : 'none';
    }

    // Load data for the active view
    if (view === 'search') {
      Search.execute();
    } else if (view === 'analytics') {
      fetchAnalytics();
    } else if (view === 'queries') {
      Queries.fetchAndRender();
    }
  }

  function fetchAnalytics() {
    var xhr = new XMLHttpRequest();
    xhr.open('GET', '/api/analytics', true);
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var data = JSON.parse(this.responseText);
          State.setAnalytics(data);
        } catch (e) { console.error('Analytics parse error:', e); }
      }
    };
    xhr.send();
  }

  function updateSourceFilter(sources) {
    var select = document.getElementById('source-filter');
    if (!select) return;

    var current = select.value;
    select.innerHTML = '<option value="">All Sources</option>';

    if (Array.isArray(sources)) {
      for (var i = 0; i < sources.length; i++) {
        var s = typeof sources[i] === 'string' ? sources[i] : sources[i].name;
        var opt = document.createElement('option');
        opt.value = s;
        opt.textContent = s;
        if (s === current) opt.selected = true;
        select.appendChild(opt);
      }
    }
  }

  // === Sources Bar (interactive source chips) ===

  function renderSourcesBar(sources) {
    var bar = document.getElementById('sources-bar');
    var chips = document.getElementById('sources-chips');
    if (!bar || !chips) return;

    if (!sources || sources.length === 0) {
      bar.style.display = 'none';
      return;
    }

    bar.style.display = '';

    var html = '';
    for (var i = 0; i < sources.length; i++) {
      var s = typeof sources[i] === 'string' ? sources[i] : sources[i].name;
      var count = typeof sources[i] === 'object' ? sources[i].log_count : 0;
      var color = Utils.sourceColor(s);
      var isExcluded = excludedSources.indexOf(s) >= 0;
      var isActive = State.state.searchSource === s;
      var chipClass = 'source-chip' + (isExcluded ? ' excluded' : '') + (isActive ? ' active' : '');
      var escapedName = Utils.escapeHtml(s).replace(/'/g, "\\'");
      var health = containerHealth[s];

      html += '<span class="' + chipClass + '" style="color:' + color + ';" ';
      html += 'onclick="App.toggleSource(\'' + escapedName + '\')" ';
      html += 'oncontextmenu="event.preventDefault();App.excludeSource(\'' + escapedName + '\')" ';
      html += 'title="Click: filter | Right-click: exclude">';
      html += '<span class="source-chip-dot" style="background:' + color + ';"></span>';
      html += Utils.escapeHtml(s);
      if (count) {
        html += '<span class="source-chip-count">' + Utils.formatNumber(count) + '</span>';
      }
      // Container health badges
      if (health) {
        if (health.restart_count > 0) {
          html += '<span class="health-badge restart" title="Restart count: ' + health.restart_count + '">&#x21bb; ' + health.restart_count + '</span>';
        }
        html += '<span class="health-badge uptime" title="Uptime: ' + formatUptime(health.uptime_secs) + '">' + formatUptimeShort(health.uptime_secs) + '</span>';
      }
      html += '</span>';
    }

    chips.innerHTML = html;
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
          // Re-render source chips with health badges
          if (State.state.sources && State.state.sources.length > 0) {
            renderSourcesBar(State.state.sources);
          }
        } catch (e) { console.error('Container health parse error:', e); }
      }
    };
    xhr.send();
  }

  function toggleSource(source) {
    // If currently filtering by this source, clear the filter
    if (State.state.searchSource === source) {
      State.state.searchSource = '';
      var select = document.getElementById('source-filter');
      if (select) select.value = '';
    } else {
      State.state.searchSource = source;
      var select2 = document.getElementById('source-filter');
      if (select2) select2.value = source;
    }
    State.state.searchPage = 1;
    Search.execute();
    // Re-render source chips to update active state
    renderSourcesBar(State.state.sources);
  }

  function excludeSource(source) {
    var idx = excludedSources.indexOf(source);
    if (idx >= 0) {
      // Re-include
      excludedSources.splice(idx, 1);
    } else {
      // Exclude
      excludedSources.push(source);
    }
    localStorage.setItem('dla_excluded_sources', JSON.stringify(excludedSources));
    renderSourcesBar(State.state.sources);

    // Send container filter to backend
    sendContainerFilter();

    // Re-execute search if active
    if (State.state.currentView === 'search') {
      Search.execute();
    }
  }

  function toggleAllSources() {
    if (excludedSources.length > 0) {
      // Re-include all
      excludedSources = [];
    } else {
      // Exclude all (user would re-include the ones they want)
      var sources = State.state.sources;
      excludedSources = [];
      for (var i = 0; i < sources.length; i++) {
        var s = typeof sources[i] === 'string' ? sources[i] : sources[i].name;
        excludedSources.push(s);
      }
    }
    localStorage.setItem('dla_excluded_sources', JSON.stringify(excludedSources));
    renderSourcesBar(State.state.sources);
    sendContainerFilter();
    if (State.state.currentView === 'search') {
      Search.execute();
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

  return {
    init: init,
    switchView: switchView,
    fetchAnalytics: fetchAnalytics,
    toggleSource: toggleSource,
    excludeSource: excludeSource,
    toggleAllSources: toggleAllSources,
    isSourceExcluded: isSourceExcluded,
    cycleTheme: cycleTheme,
  };
})();
