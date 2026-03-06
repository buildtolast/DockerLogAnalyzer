// === Detail Panel ===
var Panel = (function() {
  var isDragging = false;

  function render(entry) {
    var panel = document.getElementById('panel');
    var content = document.getElementById('panel-content');

    if (!entry) {
      panel.style.display = 'none';
      return;
    }

    panel.style.display = 'flex';
    panel.style.width = State.state.panelWidth + 'px';

    var lc = Utils.levelClass(entry.level);

    var html = '';

    // Metadata section
    html += '<div class="panel-section">';
    html += '<div class="panel-section-title">Metadata</div>';
    html += '<div class="panel-field"><span class="panel-field-label">Source</span>';
    html += '<span class="panel-field-value" style="color:' + Utils.sourceColor(entry.source || '') + '">' + Utils.escapeHtml(entry.source) + '</span></div>';
    html += '<div class="panel-field"><span class="panel-field-label">Level</span>';
    html += '<span class="panel-field-value"><span class="level-badge ' + lc + '">' + Utils.escapeHtml(entry.level || 'UNKNOWN') + '</span></span></div>';
    html += '<div class="panel-field"><span class="panel-field-label">Time</span>';
    html += '<span class="panel-field-value">' + Utils.escapeHtml(Utils.formatTimestampFull(entry.timestamp)) + '</span></div>';
    html += '<div class="panel-field"><span class="panel-field-label">File</span>';
    html += '<span class="panel-field-value">' + Utils.escapeHtml(entry.file_path || '') + '</span></div>';
    html += '</div>';

    // Message section
    html += '<div class="panel-section">';
    html += '<div class="panel-section-title">Message</div>';
    html += '<div class="panel-message">' + Utils.escapeHtml(entry.message || '') + '</div>';
    html += '</div>';

    // Raw line section
    if (entry.raw_line && entry.raw_line !== entry.message) {
      html += '<div class="panel-section">';
      html += '<div class="panel-section-title">Raw Line</div>';
      html += '<div class="panel-message">' + Utils.escapeHtml(entry.raw_line) + '</div>';
      html += '</div>';
    }

    // AI Summary button (only if available)
    if (State.state.aiAvailable) {
      html += '<div class="panel-section">';
      html += '<button class="panel-summary-btn" onclick="Panel.requestSummary()">&#129302; Generate AI Summary</button>';
      html += '<div id="panel-summary-result"></div>';
      html += '</div>';
    }

    content.innerHTML = html;
  }

  function close() {
    State.closePanel();
  }

  function requestSummary() {
    var resultEl = document.getElementById('panel-summary-result');
    if (!resultEl) return;

    resultEl.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">Generating summary...</p>';

    var now = new Date();
    var oneHourAgo = new Date(now.getTime() - 3600000);

    var body = JSON.stringify({
      from: oneHourAgo.toISOString(),
      to: now.toISOString(),
      sources: State.state.selectedLog ? [State.state.selectedLog.source] : null,
    });

    var xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/summarize', true);
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var result = JSON.parse(this.responseText);
          resultEl.innerHTML = '<div class="panel-summary-text">' + Utils.escapeHtml(result.summary_text || 'No summary available') + '</div>';
        } catch (e) {
          resultEl.innerHTML = '<p style="color:var(--level-error);font-size:var(--font-size-sm);">Error parsing summary</p>';
        }
      } else {
        resultEl.innerHTML = '<p style="color:var(--level-error);font-size:var(--font-size-sm);">Summary request failed (' + this.status + ')</p>';
      }
    };
    xhr.onerror = function() {
      resultEl.innerHTML = '<p style="color:var(--level-error);font-size:var(--font-size-sm);">Network error</p>';
    };
    xhr.send(body);
  }

  // Resizable panel
  function initResize() {
    var handle = document.getElementById('panel-resize-handle');
    var panel = document.getElementById('panel');
    if (!handle || !panel) return;

    handle.addEventListener('mousedown', function(e) {
      e.preventDefault();
      isDragging = true;
      handle.classList.add('dragging');
      document.body.style.cursor = 'col-resize';
      document.body.style.userSelect = 'none';

      var startX = e.clientX;
      var startW = panel.offsetWidth;

      function onMove(e2) {
        if (!isDragging) return;
        var dx = startX - e2.clientX;
        var newW = Math.max(280, Math.min(600, startW + dx));
        panel.style.width = newW + 'px';
        State.setPanelWidth(newW);
      }

      function onUp() {
        isDragging = false;
        handle.classList.remove('dragging');
        document.body.style.cursor = '';
        document.body.style.userSelect = '';
        document.removeEventListener('mousemove', onMove);
        document.removeEventListener('mouseup', onUp);
      }

      document.addEventListener('mousemove', onMove);
      document.addEventListener('mouseup', onUp);
    });

    // Double-click to reset
    handle.addEventListener('dblclick', function() {
      panel.style.width = '380px';
      State.setPanelWidth(380);
    });
  }

  return {
    render: render,
    close: close,
    requestSummary: requestSummary,
    initResize: initResize,
  };
})();
