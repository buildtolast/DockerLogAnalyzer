// === Analytics Dashboard Rendering ===
var Analytics = (function() {
  var cachedPatterns = []; // module-scoped for click handler access

  function renderCards(snapshots) {
    var container = document.getElementById('analytics-cards');
    if (!snapshots || !Array.isArray(snapshots) || snapshots.length === 0) {
      container.innerHTML = '<div class="empty-state"><p>No analytics data yet</p></div>';
      return;
    }

    // Aggregate across all sources
    var totals = { error: 0, warn: 0, info: 0, debug: 0, total: 0, errorRate: 0, logRate: 0 };
    var anomalyDetected = false;

    for (var i = 0; i < snapshots.length; i++) {
      var s = snapshots[i];
      totals.error += s.error_count || 0;
      totals.warn += s.warn_count || 0;
      totals.info += s.info_count || 0;
      totals.debug += s.debug_count || 0;
      totals.total += s.total_count || 0;
      totals.errorRate += s.error_rate || 0;
      totals.logRate += s.log_rate || 0;
      if (s.anomaly_detected) anomalyDetected = true;
    }

    var html = '';

    // Error card
    html += cardHtml('Errors', totals.error, 'error',
      totals.errorRate > 0 ? Utils.formatRate(totals.errorRate) : '0/s',
      anomalyDetected ? 'spike' : 'normal',
      anomalyDetected ? '⚠ Anomaly detected' : '');

    // Warnings card
    html += cardHtml('Warnings', totals.warn, 'warn',
      '', 'normal', '');

    // Total card
    html += cardHtml('Total Logs', totals.total, '',
      Utils.formatRate(totals.logRate), 'normal', '');

    // Info card
    html += cardHtml('Info', totals.info, 'info', '', 'normal', '');

    container.innerHTML = html;
  }

  function cardHtml(label, value, levelClass, trend, trendClass, badge) {
    var valueClass = levelClass ? ' ' + levelClass : '';
    var html = '<div class="analytics-card">';
    html += '<span class="card-label">' + Utils.escapeHtml(label) + '</span>';
    html += '<span class="card-value' + valueClass + '">' + Utils.formatNumber(value) + '</span>';
    if (trend) {
      html += '<span class="card-trend ' + trendClass + '">' + Utils.escapeHtml(trend) + '</span>';
    }
    if (badge) {
      html += '<span class="anomaly-badge">' + Utils.escapeHtml(badge) + '</span>';
    }
    html += '</div>';
    return html;
  }

  function renderPatterns(snapshots) {
    var container = document.getElementById('pattern-list');
    if (!snapshots || snapshots.length === 0) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">No patterns detected</p>';
      return;
    }

    // Merge patterns from all sources
    var allPatterns = [];
    for (var i = 0; i < snapshots.length; i++) {
      var patterns = snapshots[i].top_patterns;
      if (patterns) {
        for (var j = 0; j < patterns.length; j++) {
          allPatterns.push(patterns[j]);
        }
      }
    }

    // Filter out suppressed patterns
    var suppressed = State.state.suppressed;
    allPatterns = allPatterns.filter(function(p) {
      var patText = p.pattern || p.example || '';
      for (var s = 0; s < suppressed.length; s++) {
        var supTitle = suppressed[s].title;
        // Match "Repeated error: <msg>" against pattern text
        if (supTitle.indexOf('Repeated error: ') === 0) {
          var supMsg = supTitle.substring(16);
          if (patText.indexOf(supMsg.substring(0, Math.min(supMsg.length, 40))) >= 0) {
            return false;
          }
        }
      }
      return true;
    });

    // Sort by count descending
    allPatterns.sort(function(a, b) { return (b.count || 0) - (a.count || 0); });

    // Take top 10
    allPatterns = allPatterns.slice(0, 10);

    // Store at module scope for click access
    cachedPatterns = allPatterns;

    var html = '';
    for (var k = 0; k < allPatterns.length; k++) {
      var p = allPatterns[k];
      var lc = Utils.levelClass(p.level);
      html += '<div class="pattern-item" onclick="Analytics.selectPattern(' + k + ')">';
      html += '<span class="pattern-rank">' + (k + 1) + '.</span>';
      html += '<span class="pattern-level ' + lc + '"></span>';
      html += '<span class="pattern-text">' + Utils.escapeHtml(p.pattern || p.example) + '</span>';
      html += '<span class="pattern-count">&times; ' + Utils.formatNumber(p.count) + '</span>';
      html += '</div>';
    }

    container.innerHTML = html;
  }

  function renderSourceBreakdown(snapshots) {
    var container = document.getElementById('source-breakdown');
    if (!snapshots || snapshots.length === 0) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">No sources found</p>';
      return;
    }

    // Sort by error count descending
    snapshots.sort(function(a, b) { return (b.error_count || 0) - (a.error_count || 0); });

    var maxErrors = 0;
    for (var i = 0; i < snapshots.length; i++) {
      if ((snapshots[i].error_count || 0) > maxErrors) {
        maxErrors = snapshots[i].error_count;
      }
    }

    var html = '';
    var hasAnyErrors = false;
    for (var j = 0; j < snapshots.length; j++) {
      var s = snapshots[j];
      if ((s.error_count || 0) === 0) continue; // skip sources with no errors
      hasAnyErrors = true;
      var pct = maxErrors > 0 ? ((s.error_count || 0) / maxErrors * 100) : 0;
      var escapedSource = Utils.escapeHtml(s.source).replace(/'/g, "\\'");
      html += '<div class="source-bar-item" onclick="Analytics.showSourceErrors(\'' + escapedSource + '\')" title="Click to view errors for ' + Utils.escapeHtml(s.source) + '">';
      html += '<span class="source-bar-name" style="color:' + Utils.sourceColor(s.source) + '">' + Utils.escapeHtml(s.source) + '</span>';
      html += '<div class="source-bar-track"><div class="source-bar-fill error" style="width:' + pct + '%"></div></div>';
      html += '<span class="source-bar-count">' + Utils.formatNumber(s.error_count) + ' err</span>';
      html += '</div>';
    }

    if (!hasAnyErrors) {
      container.innerHTML = '<p style="color:var(--success);font-size:var(--font-size-sm);">No errors across any source</p>';
      return;
    }

    container.innerHTML = html;
  }

  function selectPattern(index) {
    if (index < 0 || index >= cachedPatterns.length) return;
    var p = cachedPatterns[index];

    // Extract a meaningful search keyword from the pattern
    var searchText = p.example || p.pattern || '';

    // Set search filters
    State.state.searchQuery = searchText;
    var searchInput = document.getElementById('search-input');
    if (searchInput) searchInput.value = searchText;

    if (p.level) {
      State.state.searchLevel = p.level;
      var levelFilter = document.getElementById('level-filter');
      if (levelFilter) levelFilter.value = p.level;
    }

    State.state.searchTimeRange = '1h';
    var timeFilter = document.getElementById('time-filter');
    if (timeFilter) timeFilter.value = '1h';

    State.state.searchPage = 1;

    // Switch to search view and execute
    State.setView('search');
    Search.execute();

    // Show pattern detail in the panel
    Panel.renderPattern(p);
  }

  // Navigate to search view filtered to show all errors for a specific source
  function showSourceErrors(source) {
    // Set search filters for this source's errors
    State.state.searchQuery = '';
    var searchInput = document.getElementById('search-input');
    if (searchInput) searchInput.value = '';

    State.state.searchLevel = 'ERROR';
    var levelFilter = document.getElementById('level-filter');
    if (levelFilter) levelFilter.value = 'ERROR';

    State.state.searchSource = source;
    var sourceFilter = document.getElementById('source-filter');
    if (sourceFilter) sourceFilter.value = source;

    State.state.searchTimeRange = '1h';
    var timeFilter = document.getElementById('time-filter');
    if (timeFilter) timeFilter.value = '1h';

    State.state.searchPage = 1;

    // Switch to search view and execute
    State.setView('search');
    Search.execute();
  }

  function render(snapshots) {
    renderCards(snapshots);
    renderPatterns(snapshots);
    renderSourceBreakdown(snapshots);
  }

  return {
    render: render,
    renderCards: renderCards,
    renderPatterns: renderPatterns,
    renderSourceBreakdown: renderSourceBreakdown,
    selectPattern: selectPattern,
    showSourceErrors: showSourceErrors,
  };
})();
