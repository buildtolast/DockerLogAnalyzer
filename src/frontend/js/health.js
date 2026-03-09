// === Health View — Aggregated Multi-Series Error/Warning Chart ===
var Health = (function() {

  // Time slider steps: 15m, 30m, 1h, 2h, 3h, 6h
  var TIME_STEPS = [15, 30, 60, 120, 180, 360];
  var currentStepIdx = 2; // default: 1h
  var refreshTimer = null;
  var selectedSource = null;
  var sliderTimer = null;
  var cachedRenderData = null;
  var showErrors = true;
  var showWarnings = true;

  // Chart padding
  var PAD_L = 52, PAD_R = 16, PAD_T = 14, PAD_B = 26;

  function formatDuration(minutes) {
    if (minutes < 60) return minutes + 'm';
    return Math.floor(minutes / 60) + 'h';
  }

  // ─── Lifecycle ───────────────────────────────────────────────

  function activate() {
    fetchAndRender();
    if (refreshTimer) clearInterval(refreshTimer);
    refreshTimer = setInterval(fetchAndRender, 30000);
    window.addEventListener('resize', onResize);
  }

  function deactivate() {
    if (refreshTimer) { clearInterval(refreshTimer); refreshTimer = null; }
    window.removeEventListener('resize', onResize);
    hideTooltip();
  }

  var resizeTimer = null;
  function onResize() {
    if (resizeTimer) clearTimeout(resizeTimer);
    resizeTimer = setTimeout(function() {
      if (cachedRenderData && State.state.currentView === 'health') {
        renderChart(cachedRenderData);
      }
    }, 150);
  }

  function refresh() { fetchAndRender(); }

  function setTimeStep(idx) {
    currentStepIdx = parseInt(idx, 10);
    var label = document.getElementById('health-duration-label');
    if (label) label.textContent = formatDuration(TIME_STEPS[currentStepIdx]);
    if (sliderTimer) clearTimeout(sliderTimer);
    sliderTimer = setTimeout(fetchAndRender, 400);
  }

  // ─── Suppression ─────────────────────────────────────────────

  function getSuppressedSources() {
    var suppressed = State.state.suppressed || [];
    var sources = {};
    var prefixes = ['ANOM|', 'HERR|', 'EERR|', 'WARN|'];
    for (var i = 0; i < suppressed.length; i++) {
      var key = suppressed[i].key || '';
      for (var p = 0; p < prefixes.length; p++) {
        if (key.indexOf(prefixes[p]) === 0) {
          var src = key.substring(prefixes[p].length);
          if (src) sources[src] = true;
        }
      }
    }
    return sources;
  }

  // ─── Data Fetching ─────────────────────────────────────────

  function fetchAndRender() {
    var minutes = TIME_STEPS[currentStepIdx] || 60;
    var hours = Math.max(1, Math.ceil(minutes / 60));

    var xhr = new XMLHttpRequest();
    xhr.open('GET', '/api/analytics/history?hours=' + hours, true);
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var data = JSON.parse(this.responseText);
          processAndRender(data, minutes);
        } catch (e) { console.error('Health data parse error:', e); }
      }
    };
    xhr.send();
  }

  // ─── Data Processing ──────────────────────────────────────

  function processAndRender(snapshots, windowMinutes) {
    var chartEl = document.getElementById('health-chart');
    var legendEl = document.getElementById('health-legend');
    if (!chartEl) return;

    if (!snapshots || snapshots.length === 0) {
      chartEl.innerHTML = '<div class="health-empty">No analytics data available yet. Data appears after the first analytics cycle (~10s).</div>';
      if (legendEl) legendEl.innerHTML = '';
      cachedRenderData = null;
      return;
    }

    // Filters
    var excludedSources = App.getExcludedSources();
    var suppressedSources = getSuppressedSources();

    var now = Date.now();
    var windowMs = windowMinutes * 60000;
    var rangeStart = now - windowMs;

    // Group by source
    var sourceMap = {};
    for (var i = 0; i < snapshots.length; i++) {
      var s = snapshots[i];
      if (!s.source) continue;
      if (excludedSources.indexOf(s.source) >= 0) continue;
      if (suppressedSources[s.source]) continue;

      var ts = new Date(s.computed_at || s.window_end).getTime();
      if (ts < rangeStart) continue;

      if (!sourceMap[s.source]) sourceMap[s.source] = [];
      sourceMap[s.source].push(s);
    }

    // Build entries sorted by total issues (most problematic first)
    var sourceEntries = [];
    for (var src in sourceMap) {
      if (!sourceMap.hasOwnProperty(src)) continue;
      var snaps = sourceMap[src];
      var totalErr = 0, totalWarn = 0;
      for (var j = 0; j < snaps.length; j++) {
        totalErr += snaps[j].error_count || 0;
        totalWarn += snaps[j].warn_count || 0;
      }
      if (totalErr + totalWarn === 0) continue;
      sourceEntries.push({
        source: src,
        snapshots: snaps,
        totalErrors: totalErr,
        totalWarnings: totalWarn,
      });
    }
    sourceEntries.sort(function(a, b) {
      return (b.totalErrors + b.totalWarnings) - (a.totalErrors + a.totalWarnings);
    });

    if (sourceEntries.length === 0) {
      chartEl.innerHTML = '<div class="health-empty">No errors or warnings in the selected time range.</div>';
      if (legendEl) legendEl.innerHTML = '';
      cachedRenderData = null;
      return;
    }

    // Bucketize
    var bucketCount = computeBucketCount(windowMinutes);
    var bucketMs = windowMs / bucketCount;

    var globalMax = 1;
    for (var si = 0; si < sourceEntries.length; si++) {
      var buckets = bucketize(sourceEntries[si].snapshots, rangeStart, bucketMs, bucketCount);
      sourceEntries[si]._buckets = buckets;
      for (var bi = 0; bi < buckets.length; bi++) {
        if (showErrors && buckets[bi].error > globalMax) globalMax = buckets[bi].error;
        if (showWarnings && buckets[bi].warn > globalMax) globalMax = buckets[bi].warn;
      }
    }

    globalMax = niceMax(globalMax);

    cachedRenderData = {
      sourceEntries: sourceEntries,
      globalMax: globalMax,
      bucketCount: bucketCount,
      bucketMs: bucketMs,
      rangeStart: rangeStart,
      windowMinutes: windowMinutes,
    };

    renderChart(cachedRenderData);
    renderLegend(sourceEntries);

    // Update timestamp
    var updatedEl = document.getElementById('health-updated');
    if (updatedEl) {
      var d = new Date();
      updatedEl.textContent = 'Updated ' + d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
    }
  }

  function niceMax(v) {
    if (v <= 5) return 5;
    if (v <= 10) return 10;
    var mag = Math.pow(10, Math.floor(Math.log10(v)));
    var norm = v / mag;
    if (norm <= 1) return mag;
    if (norm <= 2) return 2 * mag;
    if (norm <= 5) return 5 * mag;
    return 10 * mag;
  }

  function computeBucketCount(windowMinutes) {
    if (windowMinutes <= 15) return 15;
    if (windowMinutes <= 30) return 15;
    if (windowMinutes <= 60) return 20;
    if (windowMinutes <= 120) return 24;
    if (windowMinutes <= 180) return 24;
    return 30;
  }

  function bucketize(snapshots, rangeStart, bucketMs, bucketCount) {
    var buckets = [];
    for (var i = 0; i < bucketCount; i++) {
      buckets.push({ error: 0, warn: 0, ts: rangeStart + i * bucketMs });
    }
    for (var j = 0; j < snapshots.length; j++) {
      var s = snapshots[j];
      var ts = new Date(s.computed_at || s.window_end).getTime();
      var idx = Math.floor((ts - rangeStart) / bucketMs);
      if (idx < 0) idx = 0;
      if (idx >= bucketCount) idx = bucketCount - 1;
      buckets[idx].error += s.error_count || 0;
      buckets[idx].warn += s.warn_count || 0;
    }
    return buckets;
  }

  // ─── D3 Curve Generators (monotone cubic interpolation) ──
  // Uses vendored d3-shape v3.2: curveMonotoneX preserves monotonicity,
  // never overshoots local extrema — ideal for time-series data.

  var d3Line = d3.line()
    .x(function(p) { return p[0]; })
    .y(function(p) { return p[1]; })
    .curve(d3.curveMonotoneX);

  var d3AreaGen = function(baseline) {
    return d3.area()
      .x(function(p) { return p[0]; })
      .y0(baseline)
      .y1(function(p) { return p[1]; })
      .curve(d3.curveMonotoneX);
  };

  // ─── Chart Rendering ──────────────────────────────────────

  function renderChart(data) {
    var chartEl = document.getElementById('health-chart');
    if (!chartEl) return;

    var rect = chartEl.getBoundingClientRect();
    var W = Math.floor(rect.width);
    var H = Math.floor(rect.height);
    if (W < 120 || H < 80) return;

    var chartW = W - PAD_L - PAD_R;
    var chartH = H - PAD_T - PAD_B;
    var sourceEntries = data.sourceEntries;
    var globalMax = data.globalMax;
    var bucketCount = data.bucketCount;
    var xDenom = bucketCount > 1 ? bucketCount - 1 : 1;

    var svg = '<svg width="' + W + '" height="' + H + '">';

    // ── Grid lines (horizontal) ──
    var gridLines = 4;
    for (var g = 0; g <= gridLines; g++) {
      var gy = PAD_T + chartH - (g / gridLines) * chartH;
      var val = Math.round((g / gridLines) * globalMax);
      // Grid line
      if (g > 0) {
        svg += '<line x1="' + PAD_L + '" y1="' + gy.toFixed(1) + '" x2="' + (W - PAD_R) + '" y2="' + gy.toFixed(1) + '" stroke="var(--border-light)" stroke-width="1" stroke-dasharray="3,3"/>';
      }
      // Y-axis label
      svg += '<text x="' + (PAD_L - 6) + '" y="' + (gy + 3).toFixed(1) + '" text-anchor="end" fill="var(--text-muted)" font-size="10" font-family="var(--font-mono)">' + Utils.formatNumber(val) + '</text>';
    }

    // ── X-axis labels ──
    var labelCount = Math.min(bucketCount, 8);
    var labelStep = Math.max(1, Math.floor(bucketCount / labelCount));
    for (var xi = 0; xi < bucketCount; xi += labelStep) {
      var lx = PAD_L + (xi / xDenom) * chartW;
      var ts = data.rangeStart + xi * data.bucketMs;
      var d = new Date(ts);
      var timeStr = String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0');
      svg += '<text x="' + lx.toFixed(1) + '" y="' + (H - 4) + '" text-anchor="middle" fill="var(--text-muted)" font-size="10" font-family="var(--font-mono)">' + timeStr + '</text>';
    }

    // ── Axes ──
    svg += '<line x1="' + PAD_L + '" y1="' + PAD_T + '" x2="' + PAD_L + '" y2="' + (PAD_T + chartH) + '" stroke="var(--border)" stroke-width="1"/>';
    svg += '<line x1="' + PAD_L + '" y1="' + (PAD_T + chartH) + '" x2="' + (W - PAD_R) + '" y2="' + (PAD_T + chartH) + '" stroke="var(--border)" stroke-width="1"/>';

    // ── Lines per source ──
    // Draw in reverse order so the most problematic source (index 0) renders on top
    for (var si = sourceEntries.length - 1; si >= 0; si--) {
      var entry = sourceEntries[si];
      var color = Utils.sourceColor(entry.source);
      var buckets = entry._buckets;

      // Build point arrays for smooth curves
      var baseline = PAD_T + chartH;

      if (showErrors) {
        var errPts = [];
        for (var ei = 0; ei < buckets.length; ei++) {
          var ex = PAD_L + (ei / xDenom) * chartW;
          errPts.push([ex, PAD_T + chartH - (buckets[ei].error / globalMax) * chartH]);
        }
        svg += '<path d="' + d3AreaGen(baseline)(errPts) + '" fill="' + color + '" opacity="0.08"/>';
        svg += '<path d="' + d3Line(errPts) + '" fill="none" stroke="' + color + '" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>';
      }

      if (showWarnings) {
        var warnPts = [];
        for (var wi = 0; wi < buckets.length; wi++) {
          var wx = PAD_L + (wi / xDenom) * chartW;
          warnPts.push([wx, PAD_T + chartH - (buckets[wi].warn / globalMax) * chartH]);
        }
        svg += '<path d="' + d3Line(warnPts) + '" fill="none" stroke="' + color + '" stroke-width="1.5" stroke-dasharray="4,3" stroke-linejoin="round" stroke-linecap="round" opacity="0.55"/>';
      }
    }

    // ── Invisible hover overlay ──
    svg += '<rect id="health-hover-rect" x="' + PAD_L + '" y="' + PAD_T + '" width="' + chartW + '" height="' + chartH + '" fill="transparent" style="cursor:crosshair"/>';

    // ── Crosshair (hidden by default) ──
    svg += '<line id="health-crosshair" x1="0" y1="' + PAD_T + '" x2="0" y2="' + (PAD_T + chartH) + '" stroke="var(--text-muted)" stroke-width="1" stroke-dasharray="2,2" visibility="hidden"/>';

    svg += '</svg>';

    chartEl.innerHTML = svg;

    // Attach interactive events
    var hoverRect = document.getElementById('health-hover-rect');
    if (hoverRect) {
      hoverRect.addEventListener('mousemove', function(e) {
        onChartHover(e, data, chartW, chartH, xDenom);
      });
      hoverRect.addEventListener('mouseleave', function() {
        hideTooltip();
        var ch = document.getElementById('health-crosshair');
        if (ch) ch.setAttribute('visibility', 'hidden');
      });
      hoverRect.addEventListener('click', function(e) {
        onChartClick(e, data, chartW, chartH, xDenom);
      });
    }
  }

  // ─── Chart Interaction ────────────────────────────────────

  function onChartHover(e, data, chartW, chartH, xDenom) {
    var chartEl = document.getElementById('health-chart');
    if (!chartEl) return;
    var rect = chartEl.getBoundingClientRect();
    var mx = e.clientX - rect.left - PAD_L;
    var my = e.clientY - rect.top - PAD_T;

    var ratio = mx / chartW;
    var bucketIdx = Math.round(ratio * (data.bucketCount - 1));
    if (bucketIdx < 0) bucketIdx = 0;
    if (bucketIdx >= data.bucketCount) bucketIdx = data.bucketCount - 1;

    // Crosshair
    var crossX = PAD_L + (bucketIdx / xDenom) * chartW;
    var ch = document.getElementById('health-crosshair');
    if (ch) {
      ch.setAttribute('x1', crossX.toFixed(1));
      ch.setAttribute('x2', crossX.toFixed(1));
      ch.setAttribute('visibility', 'visible');
    }

    // Find nearest source line to cursor Y position
    var bestEntry = null;
    var bestDist = Infinity;
    for (var si = 0; si < data.sourceEntries.length; si++) {
      var entry = data.sourceEntries[si];
      var b = entry._buckets[bucketIdx];
      if (b.error === 0 && b.warn === 0) continue;
      var dists = [];
      if (showErrors && b.error > 0) dists.push(Math.abs(my - (chartH - (b.error / data.globalMax) * chartH)));
      if (showWarnings && b.warn > 0) dists.push(Math.abs(my - (chartH - (b.warn / data.globalMax) * chartH)));
      if (dists.length === 0) continue;
      var dist = Math.min.apply(null, dists);
      if (dist < bestDist) {
        bestDist = dist;
        bestEntry = entry;
      }
    }

    if (bestEntry && bestDist < 50) {
      var ts = data.rangeStart + bucketIdx * data.bucketMs;
      var d = new Date(ts);
      var timeStr = String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0');
      var bk = bestEntry._buckets[bucketIdx];
      var color = Utils.sourceColor(bestEntry.source);
      var html = '<div class="health-tooltip-time">' + timeStr + '</div>' +
        '<div class="health-tooltip-row">' +
          '<span class="health-tooltip-dot" style="background:' + color + '"></span>' +
          '<span style="color:' + color + '">' + Utils.escapeHtml(bestEntry.source) + '</span>' +
          (showErrors ? '<span style="color:var(--level-error)">E:' + bk.error + '</span>' : '') +
          (showWarnings ? '<span style="color:var(--level-warn)">W:' + bk.warn + '</span>' : '') +
        '</div>';
      showTooltip(html, e.clientX - rect.left, e.clientY - rect.top);
    } else {
      hideTooltip();
    }
  }

  function onChartClick(e, data, chartW, chartH, xDenom) {
    var chartEl = document.getElementById('health-chart');
    if (!chartEl) return;
    var rect = chartEl.getBoundingClientRect();
    var mx = e.clientX - rect.left - PAD_L;
    var my = e.clientY - rect.top - PAD_T;

    var ratio = mx / chartW;
    var bucketIdx = Math.round(ratio * (data.bucketCount - 1));
    if (bucketIdx < 0) bucketIdx = 0;
    if (bucketIdx >= data.bucketCount) bucketIdx = data.bucketCount - 1;

    // Find the source whose error line is closest to click Y
    var bestSource = null;
    var bestDist = Infinity;
    for (var si = 0; si < data.sourceEntries.length; si++) {
      var entry = data.sourceEntries[si];
      var b = entry._buckets[bucketIdx];
      var errY = chartH - (b.error / data.globalMax) * chartH;
      var warnY = chartH - (b.warn / data.globalMax) * chartH;
      var distErr = Math.abs(my - errY);
      var distWarn = Math.abs(my - warnY);
      var dist = Math.min(distErr, distWarn);
      if (dist < bestDist) {
        bestDist = dist;
        bestSource = entry.source;
      }
    }
    if (bestSource && bestDist < 40) {
      showDetail(bestSource);
    }
  }

  // ─── Tooltip ──────────────────────────────────────────────

  function showTooltip(html, x, y) {
    var chartEl = document.getElementById('health-chart');
    if (!chartEl) return;
    var tip = document.getElementById('health-tooltip');
    if (!tip) {
      tip = document.createElement('div');
      tip.id = 'health-tooltip';
      tip.className = 'health-tooltip';
      chartEl.appendChild(tip);
    }
    tip.innerHTML = html;
    tip.style.display = 'block';

    // Position: offset from cursor, flip if near edge
    var tipW = tip.offsetWidth;
    var tipH = tip.offsetHeight;
    var cRect = chartEl.getBoundingClientRect();

    var left = x + 14;
    var top = y - tipH / 2;

    if (left + tipW > cRect.width - 4) left = x - tipW - 14;
    if (top < 4) top = 4;
    if (top + tipH > cRect.height - 4) top = cRect.height - tipH - 4;

    tip.style.left = left + 'px';
    tip.style.top = top + 'px';
  }

  function hideTooltip() {
    var tip = document.getElementById('health-tooltip');
    if (tip) tip.style.display = 'none';
  }

  // ─── Legend ────────────────────────────────────────────────

  function renderLegend(sourceEntries) {
    var legendEl = document.getElementById('health-legend');
    if (!legendEl) return;

    var html = '';

    // Line-type toggles
    var errOff = showErrors ? '' : ' off';
    var warnOff = showWarnings ? '' : ' off';
    html += '<span class="health-legend-item health-legend-toggle' + errOff + '" data-toggle="errors" title="Toggle error lines">' +
      '<span class="health-legend-dot" style="background:var(--level-error)"></span>' +
      '<span>\u2500 Error</span>' +
    '</span>';
    html += '<span class="health-legend-item health-legend-toggle' + warnOff + '" data-toggle="warnings" title="Toggle warning lines">' +
      '<span class="health-legend-dot" style="background:var(--level-warn)"></span>' +
      '<span>\u2504 Warn</span>' +
    '</span>';
    html += '<span class="health-legend-sep"></span>';

    // Per-source items (clickable for drill-down, dot clickable for color)
    for (var i = 0; i < sourceEntries.length; i++) {
      var entry = sourceEntries[i];
      var color = Utils.sourceColor(entry.source);
      var activeClass = (selectedSource === entry.source) ? ' active' : '';
      html += '<span class="health-legend-item health-legend-source' + activeClass + '" ' +
        'data-source="' + Utils.escapeHtml(entry.source) + '" ' +
        'title="Click name to drill down">' +
        '<span class="health-legend-dot health-legend-dot-pick" data-source="' + Utils.escapeHtml(entry.source) + '" style="background:' + color + '" title="Click to change color"></span>' +
        '<span style="color:' + color + '">' + Utils.escapeHtml(entry.source) + '</span>' +
        '<span style="color:var(--level-error);margin-left:3px">' + Utils.formatNumber(entry.totalErrors) + '</span>' +
        '<span style="color:var(--level-warn)">' + Utils.formatNumber(entry.totalWarnings) + '</span>' +
      '</span>';
    }

    legendEl.innerHTML = html;

    // Event delegation: toggle click, dot click → color palette, name click → drill-down
    legendEl.onclick = function(e) {
      // Error/Warn toggle clicked
      var toggle = e.target.closest('.health-legend-toggle');
      if (toggle) {
        var which = toggle.getAttribute('data-toggle');
        if (which === 'errors') showErrors = !showErrors;
        else if (which === 'warnings') showWarnings = !showWarnings;
        // Require at least one visible
        if (!showErrors && !showWarnings) {
          if (which === 'errors') showWarnings = true;
          else showErrors = true;
        }
        fetchAndRender();
        return;
      }
      // Color dot clicked
      var dot = e.target.closest('.health-legend-dot-pick');
      if (dot) {
        e.stopPropagation();
        var src = dot.getAttribute('data-source');
        if (src) showColorPalette(src, dot);
        return;
      }
      // Source name/row clicked → drill-down
      var target = e.target.closest('.health-legend-source');
      if (target) {
        var src2 = target.getAttribute('data-source');
        if (src2) showDetail(src2);
      }
    };
  }

  // ─── Drill-Down Detail Pane ───────────────────────────────

  function showDetail(source) {
    selectedSource = source;

    // Highlight active legend item
    var items = document.querySelectorAll('.health-legend-source');
    for (var i = 0; i < items.length; i++) {
      items[i].classList.toggle('active', items[i].getAttribute('data-source') === source);
    }

    var detail = document.getElementById('health-detail');
    if (!detail) return;

    var minutes = TIME_STEPS[currentStepIdx] || 60;
    var now = new Date();
    var from = new Date(now.getTime() - minutes * 60000);

    // Show loading
    detail.style.display = 'flex';
    detail.innerHTML =
      '<div class="health-detail-header">' +
        '<span class="health-detail-title" style="color:' + Utils.sourceColor(source) + '">' +
          Utils.escapeHtml(source) + ' \u2014 Errors & Warnings (' + formatDuration(minutes) + ')' +
        '</span>' +
        '<button class="health-detail-close" onclick="Health.closeDetail()" title="Close">&times;</button>' +
      '</div>' +
      '<div class="health-detail-body"><div class="health-detail-loading">Loading logs\u2026</div></div>';

    // Fetch error + warning logs in parallel
    var params = 'source=' + encodeURIComponent(source) +
      '&from=' + encodeURIComponent(from.toISOString()) +
      '&limit=100';

    var errorDone = false, warnDone = false;
    var allEntries = [];

    function renderWhenReady() {
      if (!errorDone || !warnDone) return;
      allEntries.sort(function(a, b) {
        return new Date(b.timestamp).getTime() - new Date(a.timestamp).getTime();
      });
      renderDetailTable(allEntries, source, minutes);
    }

    var xhrErr = new XMLHttpRequest();
    xhrErr.open('GET', '/api/logs?' + params + '&level=ERROR', true);
    xhrErr.onload = function() {
      errorDone = true;
      if (this.status === 200) {
        try {
          var result = JSON.parse(this.responseText);
          allEntries = allEntries.concat(result.entries || []);
        } catch (e) { /* ignore */ }
      }
      renderWhenReady();
    };
    xhrErr.onerror = function() { errorDone = true; renderWhenReady(); };
    xhrErr.send();

    var xhrWarn = new XMLHttpRequest();
    xhrWarn.open('GET', '/api/logs?' + params + '&level=WARN', true);
    xhrWarn.onload = function() {
      warnDone = true;
      if (this.status === 200) {
        try {
          var result = JSON.parse(this.responseText);
          allEntries = allEntries.concat(result.entries || []);
        } catch (e) { /* ignore */ }
      }
      renderWhenReady();
    };
    xhrWarn.onerror = function() { warnDone = true; renderWhenReady(); };
    xhrWarn.send();
  }

  function renderDetailTable(entries, source, minutes) {
    var body = document.querySelector('#health-detail .health-detail-body');
    if (!body) return;

    if (entries.length === 0) {
      body.innerHTML = '<div class="health-detail-loading">No error or warning logs found for ' +
        Utils.escapeHtml(source) + ' in the last ' + formatDuration(minutes) + '.</div>';
      return;
    }

    var html = '<table class="health-log-table"><thead><tr>' +
      '<th class="col-time">Time</th>' +
      '<th class="col-level">Level</th>' +
      '<th class="col-msg">Message</th>' +
      '</tr></thead><tbody>';

    for (var i = 0; i < entries.length; i++) {
      var e = entries[i];
      var lc = Utils.levelClass(e.level);
      var msg = e.message || e.raw_line || '';
      var firstLine = msg.split('\n')[0];
      html += '<tr class="level-' + lc + '">' +
        '<td class="col-time">' + Utils.formatTimestampShort(e.timestamp) + '</td>' +
        '<td class="col-level"><span class="level-badge ' + lc + '">' + Utils.escapeHtml(e.level || 'UNKNOWN') + '</span></td>' +
        '<td class="col-msg" title="' + Utils.escapeHtml(firstLine) + '">' +
          Utils.escapeHtml(firstLine.length > 160 ? firstLine.substring(0, 160) + '\u2026' : firstLine) +
        '</td>' +
        '</tr>';
    }

    html += '</tbody></table>';
    body.innerHTML = html;
  }

  function closeDetail() {
    selectedSource = null;
    var detail = document.getElementById('health-detail');
    if (detail) { detail.style.display = 'none'; detail.innerHTML = ''; }
    // Remove active legend highlight
    var items = document.querySelectorAll('.health-legend-source');
    for (var i = 0; i < items.length; i++) {
      items[i].classList.remove('active');
    }
  }

  // ─── Color Palette Popup ─────────────────────────────────

  function showColorPalette(source, dotEl) {
    hideColorPalette();

    var palette = document.createElement('div');
    palette.id = 'health-color-palette';
    palette.className = 'health-color-palette';

    var currentColor = Utils.sourceColor(source);
    var presetColors = Utils.getSourceColors();

    // Swatch grid
    var html = '<div class="health-color-swatches">';
    for (var i = 0; i < presetColors.length; i++) {
      var c = presetColors[i];
      var activeClass = (c.toLowerCase() === currentColor.toLowerCase()) ? ' active' : '';
      html += '<span class="health-color-swatch' + activeClass + '" data-color="' + c + '" style="background:' + c + '" title="' + c + '"></span>';
    }
    html += '</div>';

    // Custom color + reset row
    html += '<div class="health-color-custom">' +
      '<label class="health-color-custom-label">' +
        '<input type="color" class="health-color-input" value="' + currentColor + '">' +
        '<span>Custom</span>' +
      '</label>' +
      '<span class="health-color-reset" title="Reset to default">Reset</span>' +
    '</div>';

    palette.innerHTML = html;

    // Position below the dot element
    var legendEl = document.getElementById('health-legend');
    if (legendEl) {
      legendEl.style.position = 'relative';
      legendEl.appendChild(palette);
      var dotRect = dotEl.getBoundingClientRect();
      var legendRect = legendEl.getBoundingClientRect();
      palette.style.left = Math.max(0, dotRect.left - legendRect.left - 20) + 'px';
      palette.style.top = (dotRect.bottom - legendRect.top + 4) + 'px';
    }

    // Swatch click
    palette.addEventListener('click', function(e) {
      var swatch = e.target.closest('.health-color-swatch');
      if (swatch) {
        var hex = swatch.getAttribute('data-color');
        Utils.setSourceColor(source, hex);
        hideColorPalette();
        fetchAndRender();
        return;
      }
      // Reset click
      if (e.target.closest('.health-color-reset')) {
        Utils.resetSourceColor(source);
        hideColorPalette();
        fetchAndRender();
        return;
      }
    });

    // Custom color input
    var colorInput = palette.querySelector('.health-color-input');
    if (colorInput) {
      colorInput.addEventListener('input', function() {
        Utils.setSourceColor(source, this.value);
        fetchAndRender();
      });
    }

    // Click outside to close
    setTimeout(function() {
      document.addEventListener('click', onPaletteOutsideClick);
      document.addEventListener('keydown', onPaletteEscape);
    }, 0);
  }

  function hideColorPalette() {
    var p = document.getElementById('health-color-palette');
    if (p) p.remove();
    document.removeEventListener('click', onPaletteOutsideClick);
    document.removeEventListener('keydown', onPaletteEscape);
  }

  function onPaletteOutsideClick(e) {
    var palette = document.getElementById('health-color-palette');
    if (palette && !palette.contains(e.target) && !e.target.closest('.health-legend-dot-pick')) {
      hideColorPalette();
    }
  }

  function onPaletteEscape(e) {
    if (e.key === 'Escape') hideColorPalette();
  }

  // ─── Events ───────────────────────────────────────────────

  State.on('suppressedChanged', function() {
    if (State.state.currentView === 'health') {
      fetchAndRender();
    }
  });

  // ─── Public API ───────────────────────────────────────────

  return {
    activate: activate,
    deactivate: deactivate,
    refresh: refresh,
    setTimeStep: setTimeStep,
    showDetail: showDetail,
    closeDetail: closeDetail,
  };
})();
