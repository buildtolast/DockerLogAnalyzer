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
    var tbody = document.getElementById('log-table-body');
    var emptyState = document.getElementById('empty-state');
    var pagination = document.getElementById('pagination');

    if (!results || !results.entries || results.entries.length === 0) {
      tbody.innerHTML = '';
      emptyState.style.display = 'flex';
      pagination.style.display = 'none';
      return;
    }

    emptyState.style.display = 'none';
    pagination.style.display = 'flex';

    // Build rows using DocumentFragment for flicker-free rendering
    var frag = document.createDocumentFragment();
    var suppressedCount = 0;

    for (var i = 0; i < results.entries.length; i++) {
      var entry = results.entries[i];
      var suppressed = isEntrySuppressed(entry);

      if (suppressed) {
        suppressedCount++;
      }

      var tr = document.createElement('tr');
      var lc = Utils.levelClass(entry.level);
      tr.className = 'level-' + lc;
      tr.setAttribute('data-idx', i);

      if (suppressed) {
        tr.classList.add('suppressed-match');
      }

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
      if (suppressed) {
        var suppressedBadge = document.createElement('span');
        suppressedBadge.className = 'suppressed-badge';
        suppressedBadge.textContent = 'suppressed';
        tdMsg.appendChild(suppressedBadge);
      } else {
        // Suppress button on non-suppressed entries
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
      }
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

    // Update pagination with suppressed count info
    updatePagination(results, suppressedCount);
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
      countText += ' (' + suppressedCount + ' suppressed)';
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

  return {
    renderTable: renderTable,
  };
})();
