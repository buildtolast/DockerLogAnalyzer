// === Log Table Rendering ===
var Logs = (function() {

  // ─── Pattern normalization (mirrors backend patterns.rs) ────
  var UUID_RE = /[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}/g;
  var IP_RE   = /\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}(:\d+)?\b/g;
  var HEX_RE  = /\b0x[0-9a-fA-F]+\b/g;
  var NUM_RE  = /\b\d{3,}\b/g;

  function normalizeMessage(msg) {
    return msg
      .replace(UUID_RE, '<UUID>')
      .replace(IP_RE, '<IP>')
      .replace(HEX_RE, '<HEX>')
      .replace(NUM_RE, '<N>');
  }

  // Check if an entry matches any suppressed pattern
  function isEntrySuppressed(entry) {
    var suppressed = State.state.suppressed;
    var entryMsg = entry.message || entry.raw_line || '';
    var entryFirstLine = entryMsg.split('\n')[0];
    var entryNorm = null; // lazy — only compute if needed

    for (var s = 0; s < suppressed.length; s++) {
      var sup = suppressed[s];
      var supTitle = sup.title;

      // Pattern-based suppressions (from search suppress button)
      if (sup.pattern) {
        if (entryNorm === null) entryNorm = normalizeMessage(entryFirstLine);
        if (entryNorm === sup.pattern) return true;
        continue;
      }

      // Legacy: "Repeated error: <msg>" — first 40 char prefix match
      if (supTitle.indexOf('Repeated error: ') === 0) {
        var supMsg = supTitle.substring(16);
        if (entryMsg.indexOf(supMsg.substring(0, Math.min(supMsg.length, 40))) === 0) {
          return true;
        }
      }
      // Source-based suppressions
      if (supTitle.indexOf('High error rate in ') === 0 || supTitle.indexOf('Anomaly detected in ') === 0) {
        var supSource = supTitle.replace('High error rate in ', '').replace('Anomaly detected in ', '');
        if (entry.source === supSource && (entry.level === 'ERROR' || entry.level === 'WARN')) {
          return true;
        }
      }
    }
    return false;
  }

  function renderTable(results) {
    var t0 = performance.now();
    var tbody = document.getElementById('log-table-body');
    var emptyState = document.getElementById('empty-state');
    var pagination = document.getElementById('pagination');

    if (!results || !results.entries || results.entries.length === 0) {
      tbody.innerHTML = '';
      emptyState.style.display = 'flex';
      pagination.style.display = 'none';
      var summaryEl = document.getElementById('search-summary');
      if (summaryEl) summaryEl.style.display = 'none';
      return;
    }

    emptyState.style.display = 'none';
    pagination.style.display = 'flex';

    // Build rows using DocumentFragment for flicker-free rendering
    var frag = document.createDocumentFragment();
    var suppressedCount = 0;

    for (var i = 0; i < results.entries.length; i++) {
      var entry = results.entries[i];

      // Skip suppressed entries entirely
      if (isEntrySuppressed(entry)) {
        suppressedCount++;
        continue;
      }

      var tr = document.createElement('tr');
      var lc = Utils.levelClass(entry.level);
      tr.className = 'level-' + lc;
      tr.setAttribute('data-idx', i);

      if (State.state.selectedLog && State.state.selectedLog._id === entry._id) {
        tr.classList.add('selected');
      }

      // Time
      var tdTime = document.createElement('td');
      tdTime.className = 'col-time';
      tdTime.textContent = Utils.formatTimestamp(entry.timestamp);
      tr.appendChild(tdTime);

      // Level
      var tdLevel = document.createElement('td');
      tdLevel.className = 'col-level';
      var badge = document.createElement('span');
      badge.className = 'level-badge ' + lc;
      badge.textContent = entry.level || 'UNKNOWN';
      tdLevel.appendChild(badge);
      tr.appendChild(tdLevel);

      // Source
      var tdSource = document.createElement('td');
      tdSource.className = 'col-source';
      tdSource.textContent = entry.source || '';
      tdSource.style.color = Utils.sourceColor(entry.source || '');
      tr.appendChild(tdSource);

      // Message (show first line only for multi-line entries)
      var tdMsg = document.createElement('td');
      tdMsg.className = 'col-message';
      var fullMsg = entry.message || entry.raw_line || '';
      var firstLine = fullMsg.split('\n')[0];
      tdMsg.textContent = Utils.truncate(firstLine, 200);
      var lineCount = entry.line_count || 1;
      if (lineCount > 1) {
        var mlBadge = document.createElement('span');
        mlBadge.className = 'multiline-badge';
        mlBadge.textContent = '+' + (lineCount - 1) + ' lines';
        tdMsg.appendChild(mlBadge);
      }
      // Suppress button on each entry
      var suppressBtn = document.createElement('button');
      suppressBtn.className = 'log-suppress-btn';
      suppressBtn.textContent = '\u00d7';
      suppressBtn.title = 'Suppress similar patterns';
      (function(e) {
        suppressBtn.addEventListener('click', function(ev) {
          ev.stopPropagation();
          suppressEntry(e);
        });
      })(entry);
      tdMsg.appendChild(suppressBtn);
      tr.appendChild(tdMsg);

      // Click handler
      (function(e) {
        tr.addEventListener('click', function() {
          State.selectLog(e);
        });
      })(entry);

      frag.appendChild(tr);
    }

    tbody.innerHTML = '';
    tbody.appendChild(frag);

    Perf.recordRender('Search', performance.now() - t0);

    // Update pagination with suppressed count info
    updatePagination(results, suppressedCount);

    // Auto-fetch summary on page 1
    if (results.page === 1 && results.total > 0) {
      fetchSummary();
    }

    // Update summary severity color (reflects suppression changes)
    applySummarySeverity();
  }

  function updatePagination(results, suppressedCount) {
    var pageInfo = document.getElementById('page-info');
    var prevBtn = document.getElementById('page-prev');
    var nextBtn = document.getElementById('page-next');
    var resultCount = document.getElementById('result-count');

    pageInfo.textContent = 'Page ' + results.page + ' of ' + results.pages;
    prevBtn.disabled = results.page <= 1;
    nextBtn.disabled = results.page >= results.pages;

    var countText = Utils.formatNumber(results.total) + ' results';
    if (suppressedCount > 0) {
      countText += ' (' + suppressedCount + ' hidden)';
    }
    resultCount.textContent = countText;
  }

  // Suppress a log entry by its normalized pattern
  function suppressEntry(entry) {
    var msg = entry.message || entry.raw_line || '';
    var firstLine = msg.split('\n')[0];
    var pattern = normalizeMessage(firstLine);
    var key = 'PAT|' + (entry.source || '') + '|' + pattern.substring(0, 80);

    var suppressed = State.state.suppressed.slice();
    // Check if already suppressed
    for (var i = 0; i < suppressed.length; i++) {
      if (suppressed[i].key === key || suppressed[i].pattern === pattern) return;
    }

    // Use truncated first line as readable title
    var displayMsg = firstLine.length > 60 ? firstLine.substring(0, 60) + '...' : firstLine;
    suppressed.push({
      title: 'Pattern: ' + displayMsg,
      key: key,
      pattern: pattern,
      source: entry.source || '',
      suppressed_at: new Date().toISOString(),
    });
    State.setSuppressed(suppressed);
  }

  // ─── Summary severity (drives background color) ─────────
  function computeSummarySeverity() {
    var results = State.state.searchResults;
    if (!results || !results.entries) return 'healthy';

    var errorCount = 0;
    var warnCount = 0;

    for (var i = 0; i < results.entries.length; i++) {
      var entry = results.entries[i];
      if (isEntrySuppressed(entry)) continue;
      var level = (entry.level || '').toUpperCase();
      if (level === 'ERROR' || level === 'FATAL') errorCount++;
      else if (level === 'WARN' || level === 'WARNING') warnCount++;
    }

    if (errorCount > 0) return 'error';
    if (warnCount > 0) return 'warning';
    return 'healthy';
  }

  function applySummarySeverity() {
    var el = document.getElementById('search-summary');
    if (!el || el.style.display === 'none') return;
    var severity = computeSummarySeverity();
    el.className = 'search-summary summary-' + severity;
  }

  // ─── Inline summary ───────────────────────────────────────
  var summaryRequest = null;
  var summaryRequestId = 0; // guards against stale XHR handlers
  var lastSummaryKey = '';

  // Duration slider: 5 min to 6 hours in discrete steps
  var DURATION_STEPS = [5, 10, 15, 30, 45, 60, 90, 120, 180, 240, 360];
  var summaryDurationIdx = 5; // default: 60 min (1h)

  function formatDuration(minutes) {
    if (minutes < 60) return minutes + ' min';
    var h = Math.floor(minutes / 60);
    var m = minutes % 60;
    if (m === 0) return h + 'h';
    return h + 'h ' + m + 'm';
  }

  function invalidateSummary() {
    lastSummaryKey = '';
  }

  function fetchSummary() {
    var summaryEl = document.getElementById('search-summary');
    if (!summaryEl) return;

    // Build a cache key from search params + duration + suppression + excluded sources
    var sq = State.state.searchQuery || '';
    var durationMins = DURATION_STEPS[summaryDurationIdx] || 60;
    var suppressed = State.state.suppressed || [];
    var suppressedPatterns = [];
    for (var i = 0; i < suppressed.length; i++) {
      if (suppressed[i].pattern) {
        suppressedPatterns.push(suppressed[i].pattern);
      }
    }
    var supFingerprint = suppressedPatterns.length;
    for (var si = 0; si < suppressedPatterns.length; si++) {
      supFingerprint += suppressedPatterns[si].length;
    }
    // Include excluded sources so cache busts when sources toggle
    var excludedSources = App.getExcludedSources();
    var srcKey = excludedSources.length > 0 ? excludedSources.slice().sort().join(',') : '';
    var cacheKey = sq + '|D' + durationMins + '|S' + supFingerprint + '|X' + srcKey;
    if (cacheKey === lastSummaryKey) return; // already showing this summary
    lastSummaryKey = cacheKey;

    // Compute time window from slider duration
    var now = new Date();
    var from = new Date(now.getTime() - durationMins * 60000);
    var fromISO = from.toISOString();
    var toISO = now.toISOString();

    // Included sources
    var includedSources = null;
    if (excludedSources.length > 0) {
      var allSources = State.state.sources || [];
      includedSources = [];
      for (var xi = 0; xi < allSources.length; xi++) {
        var srcName = typeof allSources[xi] === 'string' ? allSources[xi] : allSources[xi].name;
        if (excludedSources.indexOf(srcName) < 0) {
          includedSources.push(srcName);
        }
      }
    }

    // --- Smart cache: check if we can reuse a cached summary ---
    var cached = App.getCachedSummary(fromISO, toISO, includedSources, sq);
    if (cached && !App.shouldRefetchSummary(cached, suppressedPatterns)) {
      // Use cached summary — it's still valid (only additive suppressions)
      summaryEl.style.display = 'flex';
      renderInlineSummary(summaryEl, { summary_text: cached.text });
      return;
    }

    // Abort previous — increment request ID so stale handlers are ignored
    var myRequestId = ++summaryRequestId;
    if (summaryRequest) { summaryRequest.abort(); summaryRequest = null; }

    var payload = {
      from: fromISO,
      to: toISO,
    };
    if (sq) payload.query = sq;

    if (suppressedPatterns.length > 0) {
      payload.suppressed_patterns = suppressedPatterns;
    }

    if (includedSources && includedSources.length > 0) {
      payload.sources = includedSources;
    }

    summaryEl.style.display = 'flex';
    summaryEl.innerHTML = '<span class="search-summary-loading">Generating summary\u2026</span>';
    applySummarySeverity();

    var tSum0 = performance.now();
    summaryRequest = new XMLHttpRequest();
    summaryRequest.open('POST', '/api/summarize', true);
    summaryRequest.setRequestHeader('Content-Type', 'application/json');
    summaryRequest.onload = function() {
      Perf.recordXhr('Summarize', performance.now() - tSum0);
      if (myRequestId !== summaryRequestId) return; // stale — ignore
      summaryRequest = null;
      if (this.status === 200) {
        try {
          var result = JSON.parse(this.responseText);
          // Cache the summary for reuse
          App.setCachedSummary(fromISO, toISO, includedSources, sq, result.summary_text, suppressedPatterns);
          renderInlineSummary(summaryEl, result);
        } catch (e) {
          summaryEl.style.display = 'none';
        }
      } else {
        summaryEl.style.display = 'none';
      }
    };
    summaryRequest.onerror = function() {
      if (myRequestId !== summaryRequestId) return; // stale — ignore
      summaryRequest = null;
      summaryEl.style.display = 'none';
    };
    summaryRequest.send(JSON.stringify(payload));
  }

  // React to suppression changes: invalidate cache and update severity immediately
  State.on('suppressedChanged', function() {
    lastSummaryKey = '';
    applySummarySeverity();
  });

  function renderInlineSummary(el, result) {
    var text = result.summary_text || '';
    if (!text) { el.style.display = 'none'; return; }

    var durationMins = DURATION_STEPS[summaryDurationIdx] || 60;

    // Header row with label, slider, and close button
    var html = '<div class="search-summary-header">';
    html += '<span class="search-summary-label">Summary</span>';
    html += '<div class="search-summary-slider-wrap">';
    html += '<span class="search-summary-range-label">5m</span>';
    html += '<input type="range" class="search-summary-slider" min="0" max="' + (DURATION_STEPS.length - 1) + '" value="' + summaryDurationIdx + '" oninput="Logs.setSummaryDuration(this.value)">';
    html += '<span class="search-summary-range-label">6h</span>';
    html += '<span class="search-summary-duration">' + formatDuration(durationMins) + '</span>';
    html += '</div>';
    html += '<button class="search-summary-close" onclick="Logs.closeSummary()" title="Dismiss">&times;</button>';
    html += '</div>';

    // Summary paragraphs
    var paragraphs = text.split('\n\n');
    html += '<div class="search-summary-content">';
    for (var i = 0; i < paragraphs.length; i++) {
      html += '<p>' + Utils.escapeHtml(paragraphs[i]) + '</p>';
    }
    html += '</div>';

    el.innerHTML = html;
    el.style.display = 'flex';
    applySummarySeverity();
  }

  var summarySliderTimer = null;

  function setSummaryDuration(idx) {
    summaryDurationIdx = parseInt(idx, 10);
    // Update the label immediately for fluid feedback
    var label = document.querySelector('.search-summary-duration');
    if (label) label.textContent = formatDuration(DURATION_STEPS[summaryDurationIdx] || 60);
    // Debounce the API call — only fetch after user stops sliding for 400ms
    if (summarySliderTimer) clearTimeout(summarySliderTimer);
    summarySliderTimer = setTimeout(function() {
      summarySliderTimer = null;
      lastSummaryKey = '';
      fetchSummary();
    }, 400);
  }

  function closeSummary() {
    var el = document.getElementById('search-summary');
    if (el) { el.style.display = 'none'; lastSummaryKey = ''; }
  }

  return {
    renderTable: renderTable,
    closeSummary: closeSummary,
    setSummaryDuration: setSummaryDuration,
    invalidateSummary: invalidateSummary,
  };
})();
