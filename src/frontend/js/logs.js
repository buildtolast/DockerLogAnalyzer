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
    var hiddenCount = 0;

    var bypass = State.state.bypassSuppression;

    for (var i = 0; i < results.entries.length; i++) {
      var entry = results.entries[i];
      var suppressed = isEntrySuppressed(entry);

      // In normal mode, skip suppressed entries entirely
      // In bypass mode (navigating from summary), show them with a badge
      if (suppressed && !bypass) {
        hiddenCount++;
        continue;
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

      // Message
      var tdMsg = document.createElement('td');
      tdMsg.className = 'col-message';
      tdMsg.textContent = Utils.truncate(entry.message || entry.raw_line || '', 200);
      if (suppressed) {
        var suppressedBadge = document.createElement('span');
        suppressedBadge.className = 'suppressed-badge';
        suppressedBadge.textContent = 'suppressed';
        tdMsg.appendChild(suppressedBadge);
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

    // Update pagination (adjust total to reflect hidden entries)
    updatePagination(results, hiddenCount);
  }

  function updatePagination(results, hiddenCount) {
    var pageInfo = document.getElementById('page-info');
    var prevBtn = document.getElementById('page-prev');
    var nextBtn = document.getElementById('page-next');
    var resultCount = document.getElementById('result-count');

    pageInfo.textContent = 'Page ' + results.page + ' of ' + results.pages;
    prevBtn.disabled = results.page <= 1;
    nextBtn.disabled = results.page >= results.pages;

    var countText = Utils.formatNumber(results.total) + ' results';
    if (hiddenCount > 0) {
      countText += ' (' + hiddenCount + ' suppressed)';
    }
    resultCount.textContent = countText;
  }

  return {
    renderTable: renderTable,
  };
})();
