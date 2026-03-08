// === Analytics Dashboard Rendering ===
var Analytics = (function() {
  var cachedPatterns = []; // module-scoped for click handler access
  var overlayPattern = null; // module-scoped for overlay action access

  function renderCards(snapshots) {
    var container = document.getElementById('analytics-cards');
    if (!snapshots || !Array.isArray(snapshots) || snapshots.length === 0) {
      container.innerHTML = '<div class="empty-state"><p>No analytics data yet</p></div>';
      return;
    }

    // Aggregate across all sources
    var totals = { error: 0, warn: 0, info: 0, debug: 0, total: 0, errorRate: 0, logRate: 0 };
    var anomalyDetected = false;

    // Track suppressed counts by scanning patterns across all snapshots
    var suppressedErrors = 0;
    var suppressedWarns = 0;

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

      // Sum up suppressed pattern counts per level
      if (s.top_patterns) {
        for (var pi = 0; pi < s.top_patterns.length; pi++) {
          var pat = s.top_patterns[pi];
          var patText = pat.pattern || pat.example || '';
          if (isPatternSuppressed(patText)) {
            var lvl = (pat.level || '').toUpperCase();
            if (lvl === 'ERROR') {
              suppressedErrors += pat.count || 0;
            } else if (lvl === 'WARN' || lvl === 'WARNING') {
              suppressedWarns += pat.count || 0;
            }
          }
        }
      }
    }

    // Show full counts (suppressed notes are informational only)
    var suppressedTotal = suppressedErrors + suppressedWarns;

    var html = '';

    // Error card — full count, suppressed shown as note
    html += cardHtml('Errors', totals.error, 'error',
      totals.errorRate > 0 ? Utils.formatRate(totals.errorRate) : '0/s',
      anomalyDetected ? 'spike' : 'normal',
      anomalyDetected ? '⚠ Anomaly detected' : '',
      suppressedErrors > 0 ? Utils.formatNumber(suppressedErrors) + ' suppressed' : '');

    // Warnings card — full count
    html += cardHtml('Warnings', totals.warn, 'warn',
      '', 'normal', '',
      suppressedWarns > 0 ? Utils.formatNumber(suppressedWarns) + ' suppressed' : '');

    // Total card — full count
    html += cardHtml('Total Logs', totals.total, '',
      Utils.formatRate(totals.logRate), 'normal', '',
      suppressedTotal > 0 ? Utils.formatNumber(suppressedTotal) + ' suppressed' : '');

    // Info card
    html += cardHtml('Info', totals.info, 'info', '', 'normal', '', '');

    container.innerHTML = html;
  }

  function cardHtml(label, value, levelClass, trend, trendClass, badge, suppressedNote) {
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
    if (suppressedNote) {
      html += '<span class="card-suppressed-note" title="These counts are excluded because matching patterns have been suppressed">' + Utils.escapeHtml(suppressedNote) + '</span>';
    }
    html += '</div>';
    return html;
  }

  // Check if a pattern text matches any suppressed insight
  function isPatternSuppressed(patText) {
    var suppressed = State.state.suppressed;
    for (var s = 0; s < suppressed.length; s++) {
      var sup = suppressed[s];
      var supTitle = sup.title;
      var supKey = sup.key || '';

      // PAT| pattern-based match (from search tab suppress button)
      // These have a .pattern field with the normalized pattern text
      if (sup.pattern && patText === sup.pattern) {
        return true;
      }

      // Key-based match: "RE|source|first40chars" — extract the pattern portion
      if (supKey.indexOf('RE|') === 0) {
        var keyParts = supKey.split('|');
        if (keyParts.length >= 3) {
          var keyPattern = keyParts.slice(2).join('|'); // rejoin in case pattern itself contains |
          if (keyPattern && patText.indexOf(keyPattern) >= 0) {
            return true;
          }
        }
      }
      // Title-based match: "Repeated error: <msg>" against pattern text
      if (supTitle.indexOf('Repeated error: ') === 0) {
        var supMsg = supTitle.substring(16);
        if (patText.indexOf(supMsg.substring(0, Math.min(supMsg.length, 40))) >= 0) {
          return true;
        }
      }
      // Warning cluster match
      if (supTitle.indexOf('Warning cluster: ') === 0) {
        var warnMsg = supTitle.substring(17);
        if (patText.indexOf(warnMsg.substring(0, Math.min(warnMsg.length, 40))) >= 0) {
          return true;
        }
      }
    }
    return false;
  }

  function renderPatterns(snapshots) {
    var container = document.getElementById('pattern-list');
    if (!snapshots || snapshots.length === 0) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">No patterns detected</p>';
      return;
    }

    // Group patterns across all sources by normalized pattern text
    var grouped = {};  // pattern text → merged group
    for (var i = 0; i < snapshots.length; i++) {
      var patterns = snapshots[i].top_patterns;
      var sourceName = snapshots[i].source || '';
      if (!patterns) continue;
      for (var j = 0; j < patterns.length; j++) {
        var pat = patterns[j];
        var key = pat.pattern || pat.example || '';
        if (!grouped[key]) {
          grouped[key] = {
            pattern: pat.pattern,
            example: pat.example,
            level: pat.level,
            count: 0,
            _sources: [],
          };
        }
        grouped[key].count += pat.count || 0;
        if (sourceName && grouped[key]._sources.indexOf(sourceName) === -1) {
          grouped[key]._sources.push(sourceName);
        }
      }
    }

    // Convert to array
    var allPatterns = [];
    for (var gk in grouped) {
      if (grouped.hasOwnProperty(gk)) {
        allPatterns.push(grouped[gk]);
      }
    }

    // Filter out suppressed patterns entirely
    var filtered = [];
    for (var mi = 0; mi < allPatterns.length; mi++) {
      var patText = allPatterns[mi].pattern || allPatterns[mi].example || '';
      if (!isPatternSuppressed(patText)) {
        filtered.push(allPatterns[mi]);
      }
    }
    allPatterns = filtered;

    // Sort by count descending
    allPatterns.sort(function(a, b) { return (b.count || 0) - (a.count || 0); });

    // Take top 10
    allPatterns = allPatterns.slice(0, 10);

    // Store at module scope for click access
    cachedPatterns = allPatterns;

    if (allPatterns.length === 0) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">No unsuppressed error patterns detected</p>';
      return;
    }

    var html = '';
    for (var k = 0; k < allPatterns.length; k++) {
      var p = allPatterns[k];
      var lc = Utils.levelClass(p.level);
      html += '<div class="pattern-item" onclick="Analytics.selectPattern(' + k + ')">';
      html += '<span class="pattern-rank">' + (k + 1) + '.</span>';
      html += '<span class="pattern-level ' + lc + '"></span>';
      if (p._sources && p._sources.length > 0) {
        for (var si = 0; si < p._sources.length; si++) {
          html += '<span class="pattern-source" style="color:' + Utils.sourceColor(p._sources[si]) + '">' + Utils.escapeHtml(p._sources[si]) + '</span>';
        }
      }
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

    // Show full error counts (suppressed noted as informational)
    var sourceData = [];
    for (var i = 0; i < snapshots.length; i++) {
      var s = snapshots[i];
      var suppressedCount = 0;
      if (s.top_patterns) {
        for (var pi = 0; pi < s.top_patterns.length; pi++) {
          var patText = s.top_patterns[pi].pattern || s.top_patterns[pi].example || '';
          if (isPatternSuppressed(patText)) {
            suppressedCount += s.top_patterns[pi].count || 0;
          }
        }
      }
      sourceData.push({
        snapshot: s,
        suppressedCount: suppressedCount,
        errorCount: s.error_count || 0,
      });
    }

    // Sort by total error count descending
    sourceData.sort(function(a, b) { return b.errorCount - a.errorCount; });

    var maxErrors = 0;
    for (var mi = 0; mi < sourceData.length; mi++) {
      if (sourceData[mi].errorCount > maxErrors) {
        maxErrors = sourceData[mi].errorCount;
      }
    }

    var html = '';
    var hasAnyErrors = false;
    for (var j = 0; j < sourceData.length; j++) {
      var sd = sourceData[j];
      var s = sd.snapshot;
      if (sd.errorCount === 0) continue; // skip sources with no errors at all
      hasAnyErrors = true;
      var pct = maxErrors > 0 ? (sd.errorCount / maxErrors * 100) : 0;
      var escapedSource = Utils.escapeHtml(s.source).replace(/'/g, "\\'");

      var itemClass = 'source-bar-item' + (sd.suppressedCount > 0 ? ' has-suppressed' : '');
      html += '<div class="' + itemClass + '" onclick="Analytics.showSourceErrors(\'' + escapedSource + '\')" title="Click to view errors for ' + Utils.escapeHtml(s.source) + '">';
      html += '<span class="source-bar-name" style="color:' + Utils.sourceColor(s.source) + '">' + Utils.escapeHtml(s.source) + '</span>';
      html += '<div class="source-bar-track"><div class="source-bar-fill error" style="width:' + pct + '%"></div></div>';
      html += '<span class="source-bar-count">' + Utils.formatNumber(sd.errorCount) + ' err</span>';
      if (sd.suppressedCount > 0) {
        html += '<span class="source-suppressed-badge" title="' + sd.suppressedCount + ' errors from suppressed patterns">';
        html += Utils.formatNumber(sd.suppressedCount) + ' suppressed';
        html += '</span>';
      }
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

    // Fetch pattern breakdown from the API
    var params = '?pattern=' + encodeURIComponent(p.pattern || p.example || '');
    if (p.level) params += '&level=' + encodeURIComponent(p.level);
    // Only filter by source if pattern is from a single source
    if (p._sources && p._sources.length === 1) params += '&source=' + encodeURIComponent(p._sources[0]);
    params += '&hours=1';

    var xhr = new XMLHttpRequest();
    xhr.open('GET', '/api/patterns/breakdown' + params, true);
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var data = JSON.parse(this.responseText);
          showPatternBreakdown(p, data);
        } catch (e) {
          console.error('Pattern breakdown parse error:', e);
          // Fallback: navigate to search
          navigateToPatternSearch(p);
        }
      } else {
        // Fallback: navigate to search
        navigateToPatternSearch(p);
      }
    };
    xhr.onerror = function() {
      navigateToPatternSearch(p);
    };
    xhr.send();
  }

  function navigateToPatternSearch(p) {
    var searchText = p.example || p.pattern || '';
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
    State.setView('search');
    Search.execute();
    Panel.renderPattern(p);
  }

  function showPatternBreakdown(pattern, data) {
    // Remove any existing overlay
    closePatternOverlay();

    // Store for action button access
    overlayPattern = pattern;

    var lc = Utils.levelClass(pattern.level);

    var html = '<div class="pattern-overlay" onclick="Analytics.closePatternOverlay()">';
    html += '<div class="pattern-overlay-content" onclick="event.stopPropagation()">';

    // Header
    html += '<div class="pattern-overlay-header">';
    html += '<h3><span class="pattern-level ' + lc + '" style="display:inline-block;vertical-align:middle;margin-right:6px;"></span>';
    html += Utils.escapeHtml(pattern.pattern || pattern.example || '') + '</h3>';
    html += '<button class="pattern-overlay-btn" onclick="Analytics.closePatternOverlay()" title="Close">&times;</button>';
    html += '</div>';

    // Total count
    html += '<div style="font-size:var(--font-size-sm);color:var(--text-secondary);margin-bottom:12px;font-family:var(--font-mono);">';
    html += Utils.formatNumber(data.total || pattern.count || 0) + ' occurrences in the last hour';
    html += '</div>';

    // By Source section
    if (data.by_source && data.by_source.length > 0) {
      html += '<div class="pattern-breakdown-section">';
      html += '<h4>By Source</h4>';
      var maxSrcCount = data.by_source[0].count || 1;
      for (var i = 0; i < data.by_source.length; i++) {
        var src = data.by_source[i];
        var srcPct = maxSrcCount > 0 ? ((src.count || 0) / maxSrcCount * 100) : 0;
        html += '<div class="source-bar-item" style="padding:4px;">';
        html += '<span class="source-bar-name" style="color:' + Utils.sourceColor(src.source) + '">' + Utils.escapeHtml(src.source) + '</span>';
        html += '<div class="source-bar-track"><div class="source-bar-fill" style="width:' + srcPct + '%;background:' + Utils.sourceColor(src.source) + '"></div></div>';
        html += '<span class="source-bar-count">' + Utils.formatNumber(src.count) + '</span>';
        html += '</div>';
      }
      html += '</div>';
    }

    // By Variation section
    if (data.by_variation && data.by_variation.length > 0) {
      html += '<div class="pattern-breakdown-section">';
      html += '<h4>Top Variations</h4>';
      for (var j = 0; j < data.by_variation.length; j++) {
        var v = data.by_variation[j];
        var escapedMsg = Utils.escapeHtml(v.message).replace(/'/g, "\\'").replace(/"/g, '&quot;');
        html += '<div class="pattern-variation-item" onclick="Analytics.selectVariation(\'' + escapedMsg + '\')" title="Click to search for this variation">';
        html += '<span class="pattern-variation-text">' + Utils.escapeHtml(v.message) + '</span>';
        html += '<span class="pattern-variation-count">&times; ' + Utils.formatNumber(v.count) + '</span>';
        html += '</div>';
      }
      html += '</div>';
    }

    // Actions
    var escapedSearch = Utils.escapeHtml(pattern.example || pattern.pattern || '').replace(/'/g, "\\'").replace(/"/g, '&quot;');
    html += '<div class="pattern-overlay-actions">';
    html += '<button class="pattern-overlay-btn primary" onclick="Analytics.viewOverlayPatternInSearch()">View all in search</button>';
    html += '<button class="pattern-overlay-btn danger" onclick="Analytics.suppressOverlayPattern()">Suppress pattern</button>';
    html += '<button class="pattern-overlay-btn" onclick="Analytics.closePatternOverlay()">Close</button>';
    html += '</div>';

    html += '</div></div>';

    // Insert overlay into document
    var overlay = document.createElement('div');
    overlay.id = 'pattern-breakdown-overlay';
    overlay.innerHTML = html;
    document.body.appendChild(overlay);

    // Close on Escape
    document.addEventListener('keydown', patternOverlayEscHandler);
  }

  function viewOverlayPatternInSearch() {
    if (!overlayPattern) return;
    closePatternOverlay();
    navigateToPatternSearch(overlayPattern);
  }

  function suppressOverlayPattern() {
    if (!overlayPattern) return;
    var msg = overlayPattern.example || overlayPattern.pattern || '';
    closePatternOverlay();
    Insights.suppressByTitle('Repeated error: ' + msg);
  }

  function patternOverlayEscHandler(e) {
    if (e.key === 'Escape') {
      closePatternOverlay();
    }
  }

  function closePatternOverlay() {
    var existing = document.getElementById('pattern-breakdown-overlay');
    if (existing) existing.remove();
    document.removeEventListener('keydown', patternOverlayEscHandler);
  }

  function selectVariation(message) {
    closePatternOverlay();
    // Navigate to search with this exact variation
    State.state.searchQuery = message;
    var searchInput = document.getElementById('search-input');
    if (searchInput) searchInput.value = message;

    State.state.searchTimeRange = '1h';
    var timeFilter = document.getElementById('time-filter');
    if (timeFilter) timeFilter.value = '1h';

    State.state.searchPage = 1;
    State.setView('search');
    Search.execute();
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

  // === Time-series Log Volume Chart ===

  var timelineHours = 6; // default range

  function fetchAndRenderTimeline() {
    var container = document.getElementById('analytics-timeline');
    if (!container) return;

    var xhr = new XMLHttpRequest();
    xhr.open('GET', '/api/analytics/history?hours=' + timelineHours, true);
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var data = JSON.parse(this.responseText);
          renderTimeline(data);
        } catch (e) { console.error('Timeline parse error:', e); }
      }
    };
    xhr.send();
  }

  function renderTimeline(snapshots) {
    var container = document.getElementById('timeline-chart');
    if (!container) return;

    if (!snapshots || snapshots.length === 0) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);text-align:center;padding:24px;">No history data available</p>';
      return;
    }

    // Determine bucket size based on timelineHours
    var bucketMs;
    if (timelineHours <= 1) bucketMs = 5 * 60000;       // 5 min
    else if (timelineHours <= 6) bucketMs = 15 * 60000;  // 15 min
    else if (timelineHours <= 24) bucketMs = 60 * 60000; // 1 hour
    else bucketMs = 4 * 60 * 60000;                      // 4 hours

    // Find time range
    var now = Date.now();
    var rangeStart = now - timelineHours * 3600000;

    // Aggregate snapshots into time buckets (sum across sources, excluding hidden)
    var excludedSources = App.getExcludedSources();
    var buckets = {};
    for (var i = 0; i < snapshots.length; i++) {
      var s = snapshots[i];
      if (excludedSources.length > 0 && s.source && excludedSources.indexOf(s.source) >= 0) continue;
      var ts = new Date(s.computed_at || s.window_end).getTime();
      if (ts < rangeStart) continue;
      var bucketKey = Math.floor(ts / bucketMs) * bucketMs;
      if (!buckets[bucketKey]) {
        buckets[bucketKey] = { error: 0, warn: 0, info: 0, debug: 0, total: 0 };
      }
      buckets[bucketKey].error += s.error_count || 0;
      buckets[bucketKey].warn += s.warn_count || 0;
      buckets[bucketKey].info += s.info_count || 0;
      buckets[bucketKey].debug += s.debug_count || 0;
      buckets[bucketKey].total += s.total_count || 0;
    }

    // Sort bucket keys and build data array
    var keys = Object.keys(buckets).map(Number).sort(function(a, b) { return a - b; });
    if (keys.length === 0) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);text-align:center;padding:24px;">No data in selected range</p>';
      return;
    }

    // Fill gaps
    var filledKeys = [];
    for (var t = Math.floor(rangeStart / bucketMs) * bucketMs; t <= now; t += bucketMs) {
      filledKeys.push(t);
      if (!buckets[t]) {
        buckets[t] = { error: 0, warn: 0, info: 0, debug: 0, total: 0 };
      }
    }

    // Find max for scaling
    var maxTotal = 1;
    for (var j = 0; j < filledKeys.length; j++) {
      if (buckets[filledKeys[j]].total > maxTotal) {
        maxTotal = buckets[filledKeys[j]].total;
      }
    }

    // SVG dimensions
    var svgW = container.clientWidth || 600;
    var svgH = 140;
    var padL = 48, padR = 12, padT = 8, padB = 28;
    var chartW = svgW - padL - padR;
    var chartH = svgH - padT - padB;
    var barW = Math.max(2, Math.floor(chartW / filledKeys.length) - 1);
    var gap = Math.max(1, Math.floor(chartW / filledKeys.length) - barW);

    var svg = '<svg width="' + svgW + '" height="' + svgH + '" viewBox="0 0 ' + svgW + ' ' + svgH + '">';

    // Y-axis labels
    var ySteps = [0, 0.25, 0.5, 0.75, 1.0];
    for (var yi = 0; yi < ySteps.length; yi++) {
      var yVal = Math.round(maxTotal * ySteps[yi]);
      var yPos = padT + chartH - chartH * ySteps[yi];
      svg += '<line x1="' + padL + '" y1="' + yPos + '" x2="' + (svgW - padR) + '" y2="' + yPos + '" stroke="var(--border-light)" stroke-width="0.5" stroke-dasharray="3,3"/>';
      if (yi > 0) {
        svg += '<text x="' + (padL - 6) + '" y="' + (yPos + 3) + '" fill="var(--text-muted)" font-size="9" font-family="var(--font-mono)" text-anchor="end">' + Utils.formatNumber(yVal) + '</text>';
      }
    }

    // Bars — stacked: debug (bottom, gray), info (blue), warn (yellow), error (red, top)
    for (var k = 0; k < filledKeys.length; k++) {
      var b = buckets[filledKeys[k]];
      var x = padL + k * (barW + gap);
      var totalH = b.total > 0 ? (b.total / maxTotal) * chartH : 0;

      if (totalH < 1) continue;

      // Stack from bottom: debug, info, warn, error
      var segments = [
        { val: b.debug, color: 'var(--level-debug)' },
        { val: b.info,  color: 'var(--level-info)' },
        { val: b.warn,  color: 'var(--level-warn)' },
        { val: b.error, color: 'var(--level-error)' },
      ];

      var yBottom = padT + chartH;
      for (var si = 0; si < segments.length; si++) {
        if (segments[si].val <= 0) continue;
        var segH = (segments[si].val / maxTotal) * chartH;
        if (segH < 0.5) segH = 0.5;
        yBottom -= segH;
        svg += '<rect x="' + x + '" y="' + yBottom + '" width="' + barW + '" height="' + segH + '" fill="' + segments[si].color + '" rx="1" opacity="0.85">';
        svg += '<title>' + formatBucketTime(filledKeys[k]) + '\\nTotal: ' + b.total + ' | Err: ' + b.error + ' | Warn: ' + b.warn + ' | Info: ' + b.info + '</title>';
        svg += '</rect>';
      }
    }

    // X-axis time labels (show ~6 labels)
    var labelInterval = Math.max(1, Math.floor(filledKeys.length / 6));
    for (var li = 0; li < filledKeys.length; li += labelInterval) {
      var lx = padL + li * (barW + gap) + barW / 2;
      var label = formatBucketTime(filledKeys[li]);
      svg += '<text x="' + lx + '" y="' + (svgH - 4) + '" fill="var(--text-muted)" font-size="9" font-family="var(--font-mono)" text-anchor="middle">' + label + '</text>';
    }

    svg += '</svg>';
    container.innerHTML = svg;
  }

  function formatBucketTime(ts) {
    var d = new Date(ts);
    var h = String(d.getHours()).padStart(2, '0');
    var m = String(d.getMinutes()).padStart(2, '0');
    if (timelineHours > 24) {
      var mo = String(d.getMonth() + 1).padStart(2, '0');
      var day = String(d.getDate()).padStart(2, '0');
      return mo + '/' + day + ' ' + h + ':' + m;
    }
    return h + ':' + m;
  }

  function setTimelineRange(hours) {
    timelineHours = hours;
    // Update active button
    var btns = document.querySelectorAll('.timeline-range-btn');
    for (var i = 0; i < btns.length; i++) {
      btns[i].classList.toggle('active', parseInt(btns[i].getAttribute('data-hours')) === hours);
    }
    fetchAndRenderTimeline();
  }

  function render(snapshots) {
    var t0 = performance.now();
    renderCards(snapshots);
    renderPatterns(snapshots);
    renderSourceBreakdown(snapshots);
    fetchAndRenderTimeline();
    Perf.recordRender('Analytics', performance.now() - t0);
    // Update "last refreshed" timestamp
    var updatedEl = document.getElementById('analytics-updated');
    if (updatedEl) {
      var now = new Date();
      updatedEl.textContent = 'Updated ' + now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
    }
  }

  return {
    render: render,
    renderCards: renderCards,
    renderPatterns: renderPatterns,
    renderSourceBreakdown: renderSourceBreakdown,
    selectPattern: selectPattern,
    navigateToPatternSearch: navigateToPatternSearch,
    showSourceErrors: showSourceErrors,
    setTimelineRange: setTimelineRange,
    fetchAndRenderTimeline: fetchAndRenderTimeline,
    closePatternOverlay: closePatternOverlay,
    selectVariation: selectVariation,
    viewOverlayPatternInSearch: viewOverlayPatternInSearch,
    suppressOverlayPattern: suppressOverlayPattern,
  };
})();
