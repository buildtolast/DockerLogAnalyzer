// === Log Table Rendering ===
var Logs = (function() {

  // Check if an entry matches any suppressed pattern
  function isEntrySuppressed(entry) {
    var suppressed = State.state.suppressed;
    for (var s = 0; s < suppressed.length; s++) {
      var supTitle = suppressed[s].title;
      // Match "Repeated error: <msg>" patterns against entry message
      if (supTitle.indexOf('Repeated error: ') === 0) {
        var supMsg = supTitle.substring(16); // after "Repeated error: "
        var entryMsg = entry.message || entry.raw_line || '';
        if (entryMsg.indexOf(supMsg.substring(0, Math.min(supMsg.length, 40))) === 0) {
          return true;
        }
      }
      // Match source-based suppressions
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
        suppressBtn.title = 'Suppress this pattern';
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

  // Suppress a log entry by its message pattern
  function suppressEntry(entry) {
    var msg = entry.message || entry.raw_line || '';
    // Use first 40 chars for matching (same logic as isEntrySuppressed)
    var patternMsg = msg.split('\n')[0].substring(0, 40);
    var title = 'Repeated error: ' + patternMsg;
    var key = 'RE|' + (entry.source || '') + '|' + patternMsg;

    var suppressed = State.state.suppressed.slice();
    // Check if already suppressed
    for (var i = 0; i < suppressed.length; i++) {
      if ((suppressed[i].key && suppressed[i].key === key) || suppressed[i].title === title) return;
    }

    suppressed.push({
      title: title,
      key: key,
      source: entry.source || '',
      suppressed_at: new Date().toISOString(),
    });
    State.setSuppressed(suppressed);
  }

  return {
    renderTable: renderTable,
  };
})();
