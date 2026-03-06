// === Log Table Rendering ===
var Logs = (function() {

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

    for (var i = 0; i < results.entries.length; i++) {
      var entry = results.entries[i];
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

      // Message
      var tdMsg = document.createElement('td');
      tdMsg.className = 'col-message';
      tdMsg.textContent = Utils.truncate(entry.message || entry.raw_line || '', 200);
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

    // Update pagination
    updatePagination(results);
  }

  function updatePagination(results) {
    var pageInfo = document.getElementById('page-info');
    var prevBtn = document.getElementById('page-prev');
    var nextBtn = document.getElementById('page-next');
    var resultCount = document.getElementById('result-count');

    pageInfo.textContent = 'Page ' + results.page + ' of ' + results.pages;
    prevBtn.disabled = results.page <= 1;
    nextBtn.disabled = results.page >= results.pages;
    resultCount.textContent = Utils.formatNumber(results.total) + ' results';
  }

  return {
    renderTable: renderTable,
  };
})();
