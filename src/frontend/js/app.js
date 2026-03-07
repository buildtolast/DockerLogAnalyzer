// === Main App Logic ===
var App = (function() {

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
        Stream.appendEntries(entries);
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

    // Sources changed → update source filter dropdown
    State.on('sourcesChanged', function(sources) {
      updateSourceFilter(sources);
      updateStatusBar();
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

    // Show/hide search bar
    var searchBar = document.getElementById('search-bar');
    if (searchBar) {
      searchBar.style.display = (view === 'search') ? '' : 'none';
    }

    // Load data for the active view
    if (view === 'search') {
      Search.execute();
    } else if (view === 'analytics') {
      fetchAnalytics();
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

  function updateStatusBar() {
    var el = document.getElementById('sources-summary');
    if (!el) return;

    var sources = State.state.sources;
    if (!sources || sources.length === 0) {
      el.innerHTML = '<span class="statusbar-label">Sources:</span> <span style="color:var(--text-muted);">None discovered</span>';
      return;
    }

    var html = '<span class="statusbar-label">Sources:</span> ';
    for (var i = 0; i < sources.length; i++) {
      var s = typeof sources[i] === 'string' ? sources[i] : sources[i].name;
      var count = typeof sources[i] === 'object' ? sources[i].log_count : '';
      var color = Utils.sourceColor(s);
      if (i > 0) html += ' <span class="statusbar-sep">&middot;</span> ';
      html += '<span class="statusbar-source" style="color:' + color + ';">' + Utils.escapeHtml(s) + '</span>';
      if (count) {
        html += '<span class="statusbar-count">' + Utils.formatNumber(count) + '</span>';
      }
    }
    el.innerHTML = html;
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
  };
})();
