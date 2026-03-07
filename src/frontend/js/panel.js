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
    if ((entry.line_count || 1) > 1) {
      html += '<div class="panel-field"><span class="panel-field-label">Lines</span>';
      html += '<span class="panel-field-value" style="font-family:var(--font-mono);">' + entry.line_count + ' lines merged (stack trace / multi-line)</span></div>';
    }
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

    // Summary button — always available (uses local narrative when no API key)
    html += '<div class="panel-section">';
    var sq = State.state.searchQuery || '';
    var btnLabel = sq
      ? '&#128202; Summarize &ldquo;' + Utils.escapeHtml(sq) + '&rdquo;'
      : '&#128202; Summarize recent activity';
    html += '<button class="panel-summary-btn" onclick="Panel.requestSummary()">' + btnLabel + '</button>';
    html += '<div id="panel-summary-result"></div>';
    html += '</div>';

    content.innerHTML = html;
  }

  function close() {
    State.closePanel();
  }

  function requestSummary() {
    var resultEl = document.getElementById('panel-summary-result');
    if (!resultEl) return;

    var sq = State.state.searchQuery || '';
    var loadingMsg = sq
      ? 'Generating narrative for &ldquo;' + Utils.escapeHtml(sq) + '&rdquo;...'
      : 'Generating narrative summary...';
    resultEl.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">' + loadingMsg + '</p>';

    var now = new Date();
    var oneHourAgo = new Date(now.getTime() - 3600000);

    var payload = {
      from: oneHourAgo.toISOString(),
      to: now.toISOString(),
      sources: State.state.selectedLog ? [State.state.selectedLog.source] : null,
    };
    if (sq) payload.query = sq;
    var body = JSON.stringify(payload);

    var xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/summarize', true);
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var result = JSON.parse(this.responseText);
          renderSummaryResult(resultEl, result);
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

  function renderSummaryResult(container, result) {
    var html = '';

    // Render narrative text as paragraphs
    var text = result.summary_text || 'No summary available';
    var paragraphs = text.split('\n\n');
    html += '<div class="panel-summary-text">';
    for (var i = 0; i < paragraphs.length; i++) {
      var p = paragraphs[i].replace(/\n/g, '<br>');
      html += '<p>' + p + '</p>';
    }
    html += '</div>';

    // Render log references as clickable links for navigation
    var refs = result.references || [];
    if (refs.length > 0) {
      html += '<div class="panel-summary-refs">';
      html += '<div class="panel-section-title" style="margin-top:8px;font-size:var(--font-size-xs);">Jump to related logs</div>';
      for (var j = 0; j < refs.length; j++) {
        var ref = refs[j];
        var ts = ref.timestamp || '';
        var shortTs = ts.substring(11, 19); // HH:MM:SS from ISO
        var levelCls = Utils.levelClass(ref.level || 'UNKNOWN');
        var escapedMsg = Utils.escapeHtml(ref.message).replace(/'/g, "\\'").replace(/"/g, '&quot;');
        html += '<div class="summary-ref-link">';
        html += '<span onclick="Panel.navigateToLog(\'' + Utils.escapeHtml(ts) + '\', \'' + Utils.escapeHtml(ref.source) + '\')" style="cursor:pointer;flex:1;display:flex;align-items:center;gap:4px;">';
        html += '<span class="level-badge ' + levelCls + '" style="font-size:9px;padding:1px 4px;">' + Utils.escapeHtml(ref.level) + '</span> ';
        html += '<span style="color:var(--text-muted);font-size:var(--font-size-xs);">' + shortTs + '</span> ';
        html += '<span style="color:' + Utils.sourceColor(ref.source || '') + ';font-size:var(--font-size-xs);">' + Utils.escapeHtml(ref.source) + '</span> ';
        html += '<span style="font-size:var(--font-size-xs);">' + Utils.escapeHtml(ref.message) + '</span>';
        html += '</span>';
        html += '<button class="suppressed-restore-btn" onclick="event.stopPropagation();Insights.suppressByTitle(\'Repeated error: ' + escapedMsg + '\')" title="Suppress this pattern" style="font-size:9px;padding:1px 6px;">&times;</button>';
        html += '</div>';
      }
      html += '</div>';
    }

    container.innerHTML = html;
  }

  function navigateToLog(timestamp, source) {
    // Switch to search view and search for logs around this timestamp
    if (!timestamp) return;
    var ts = new Date(timestamp);
    // Create a 2-minute window around the event
    var from = new Date(ts.getTime() - 60000);
    var to = new Date(ts.getTime() + 60000);

    // Set search filters
    State.state.searchSource = source || '';
    State.state.searchTimeRange = 'custom';
    State.state.searchPage = 1;

    // Switch to search view
    State.setView('search');

    // Update the source filter dropdown
    var sourceEl = document.getElementById('source-filter');
    if (sourceEl) sourceEl.value = source || '';

    // Execute a custom search with the time window
    var params = '?limit=50&page=1';
    if (source) params += '&source=' + encodeURIComponent(source);
    params += '&from=' + encodeURIComponent(from.toISOString());
    params += '&to=' + encodeURIComponent(to.toISOString());

    var xhr = new XMLHttpRequest();
    xhr.open('GET', '/api/logs' + params, true);
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var results = JSON.parse(this.responseText);
          State.setSearchResults(results);
        } catch (e) {
          console.error('Search parse error:', e);
        }
      }
    };
    xhr.send();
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

  function renderPattern(pattern) {
    var panel = document.getElementById('panel');
    var content = document.getElementById('panel-content');
    var title = document.getElementById('panel-title');

    if (!pattern) {
      panel.style.display = 'none';
      return;
    }

    panel.style.display = 'flex';
    panel.style.width = State.state.panelWidth + 'px';
    if (title) title.textContent = 'Pattern Detail';

    var lc = Utils.levelClass(pattern.level);

    var html = '';

    // Pattern info
    html += '<div class="panel-section">';
    html += '<div class="panel-section-title">Error Pattern</div>';
    html += '<div class="panel-field"><span class="panel-field-label">Level</span>';
    html += '<span class="panel-field-value"><span class="level-badge ' + lc + '">' + Utils.escapeHtml(pattern.level || 'UNKNOWN') + '</span></span></div>';
    html += '<div class="panel-field"><span class="panel-field-label">Occurrences</span>';
    html += '<span class="panel-field-value" style="font-family:var(--font-mono);font-weight:600;">' + Utils.formatNumber(pattern.count) + '</span></div>';
    html += '</div>';

    // Full pattern text
    html += '<div class="panel-section">';
    html += '<div class="panel-section-title">Pattern</div>';
    html += '<div class="panel-message" style="user-select:text;cursor:text;">' + Utils.escapeHtml(pattern.pattern || '') + '</div>';
    html += '</div>';

    // Example message
    if (pattern.example) {
      html += '<div class="panel-section">';
      html += '<div class="panel-section-title">Example</div>';
      html += '<div class="panel-message" style="user-select:text;cursor:text;">' + Utils.escapeHtml(pattern.example) + '</div>';
      html += '</div>';
    }

    // Action buttons
    html += '<div class="panel-section">';
    var escapedExample = Utils.escapeHtml(pattern.example || pattern.pattern || '').replace(/'/g, "\\'").replace(/"/g, '&quot;');
    html += '<button class="panel-summary-btn" onclick="State.state.searchQuery=\'' + escapedExample + '\';document.getElementById(\'search-input\').value=\'' + escapedExample + '\';State.setView(\'search\');Search.execute();">&#128269; Search for this pattern</button>';
    html += '</div>';

    content.innerHTML = html;
  }

  function renderQueryDetail(q) {
    var panel = document.getElementById('panel');
    var content = document.getElementById('panel-content');
    var title = document.getElementById('panel-title');

    if (!q) {
      panel.style.display = 'none';
      return;
    }

    panel.style.display = 'flex';
    panel.style.width = State.state.panelWidth + 'px';
    if (title) title.textContent = 'Query Detail';

    var dur = q.duration_ms != null ? Math.round(q.duration_ms) : null;
    var durCls = dur != null ? (dur > 200 ? 'error' : dur > 50 ? 'warn' : 'info') : '';

    var html = '';

    // Query metadata
    html += '<div class="panel-section">';
    html += '<div class="panel-section-title">Query Info</div>';
    html += '<div class="panel-field"><span class="panel-field-label">Operation</span>';
    html += '<span class="panel-field-value"><span class="query-operation-badge">' + Utils.escapeHtml(q.operation || '') + '</span></span></div>';
    html += '<div class="panel-field"><span class="panel-field-label">Collection</span>';
    html += '<span class="panel-field-value" style="color:' + Utils.sourceColor(q.collection_name || '') + ';font-weight:600;">' + Utils.escapeHtml(q.collection_name || '') + '</span></div>';
    if (dur != null) {
      html += '<div class="panel-field"><span class="panel-field-label">Duration</span>';
      html += '<span class="panel-field-value"><span class="query-duration-badge ' + durCls + '">' + dur + 'ms</span></span></div>';
    }
    html += '<div class="panel-field"><span class="panel-field-label">Source</span>';
    html += '<span class="panel-field-value" style="color:' + Utils.sourceColor(q.source || '') + '">' + Utils.escapeHtml(q.source || '') + '</span></div>';
    html += '<div class="panel-field"><span class="panel-field-label">Time</span>';
    html += '<span class="panel-field-value">' + Utils.escapeHtml(q.timestamp ? Utils.formatTimestampFull(q.timestamp) : '') + '</span></div>';
    html += '</div>';

    // Extracted query body (filter/document)
    if (q.query_body) {
      html += '<div class="panel-section">';
      html += '<div class="panel-section-title">Query Filter</div>';
      html += '<div class="panel-message" style="user-select:text;cursor:text;font-family:var(--font-mono);font-size:var(--font-size-xs);">' + Utils.escapeHtml(q.query_body) + '</div>';
      html += '</div>';
    }

    // Query shape (normalized)
    if (q.query_shape) {
      html += '<div class="panel-section">';
      html += '<div class="panel-section-title">Query Shape</div>';
      html += '<div class="panel-message" style="user-select:text;cursor:text;font-family:var(--font-mono);font-size:var(--font-size-xs);color:var(--text-muted);">' + Utils.escapeHtml(q.query_shape) + '</div>';
      html += '</div>';
    }

    // Full query text (collapsed)
    html += '<div class="panel-section">';
    html += '<div class="panel-section-title">Full Log Line</div>';
    html += '<div class="panel-message" style="user-select:text;cursor:text;font-size:var(--font-size-xs);color:var(--text-muted);">' + Utils.escapeHtml(q.query_text || q.raw_line || '') + '</div>';
    html += '</div>';

    // Explain plan section (only if query_body is available)
    if (q.query_body) {
      html += '<div class="panel-section">';
      html += '<div class="panel-section-title">Explain Plan</div>';
      var escapedCollection = Utils.escapeHtml(q.collection_name || '').replace(/'/g, "\\'");
      var escapedBody = Utils.escapeHtml(q.query_body).replace(/'/g, "\\'").replace(/"/g, '&quot;');
      var escapedOp = Utils.escapeHtml(q.operation || '').replace(/'/g, "\\'");
      html += '<button class="panel-summary-btn" onclick="Panel.requestExplain(\'' + escapedCollection + '\', \'' + escapedBody + '\', \'' + escapedOp + '\')">Run Explain Plan</button>';
      html += '<div id="panel-explain-result"></div>';
      html += '</div>';
    }

    content.innerHTML = html;
  }

  // ─── Shape Detail (grouped query pattern) ───────────────────

  function renderShapeDetail(shape) {
    var panel = document.getElementById('panel');
    var content = document.getElementById('panel-content');
    var title = document.getElementById('panel-title');

    if (!shape) {
      panel.style.display = 'none';
      return;
    }

    panel.style.display = 'flex';
    panel.style.width = State.state.panelWidth + 'px';
    if (title) title.textContent = 'Query Pattern';

    var avgDur = Math.round(shape.avg_duration_ms);
    var maxDur = Math.round(shape.max_duration_ms);
    var minDur = Math.round(shape.min_duration_ms);
    var durCls = avgDur > 200 ? 'error' : avgDur > 50 ? 'warn' : 'info';

    var html = '';

    // Pattern info
    html += '<div class="panel-section">';
    html += '<div class="panel-section-title">Pattern Info</div>';
    html += '<div class="panel-field"><span class="panel-field-label">Operation</span>';
    html += '<span class="panel-field-value"><span class="query-operation-badge">' + Utils.escapeHtml(shape.operation) + '</span></span></div>';
    html += '<div class="panel-field"><span class="panel-field-label">Collection</span>';
    html += '<span class="panel-field-value" style="color:' + Utils.sourceColor(shape.collection_name) + ';font-weight:600;">' + Utils.escapeHtml(shape.collection_name) + '</span></div>';
    html += '<div class="panel-field"><span class="panel-field-label">Executions</span>';
    html += '<span class="panel-field-value" style="font-family:var(--font-mono);font-weight:600;">' + Utils.formatNumber(shape.count) + '</span></div>';
    html += '<div class="panel-field"><span class="panel-field-label">Avg Duration</span>';
    html += '<span class="panel-field-value"><span class="query-duration-badge ' + durCls + '">' + avgDur + 'ms</span></span></div>';
    html += '<div class="panel-field"><span class="panel-field-label">Max Duration</span>';
    html += '<span class="panel-field-value"><span class="query-duration-badge ' + (maxDur > 200 ? 'error' : maxDur > 50 ? 'warn' : 'info') + '">' + maxDur + 'ms</span></span></div>';
    html += '<div class="panel-field"><span class="panel-field-label">Min Duration</span>';
    html += '<span class="panel-field-value"><span class="query-duration-badge info">' + minDur + 'ms</span></span></div>';

    if (shape.sources && shape.sources.length > 0) {
      html += '<div class="panel-field"><span class="panel-field-label">Sources</span>';
      html += '<span class="panel-field-value">';
      for (var i = 0; i < shape.sources.length; i++) {
        if (i > 0) html += ', ';
        html += '<span style="color:' + Utils.sourceColor(shape.sources[i]) + '">' + Utils.escapeHtml(shape.sources[i]) + '</span>';
      }
      html += '</span></div>';
    }

    if (shape.first_seen) {
      html += '<div class="panel-field"><span class="panel-field-label">First Seen</span>';
      html += '<span class="panel-field-value">' + Utils.escapeHtml(Utils.formatTimestampFull(shape.first_seen)) + '</span></div>';
    }
    if (shape.last_seen) {
      html += '<div class="panel-field"><span class="panel-field-label">Last Seen</span>';
      html += '<span class="panel-field-value">' + Utils.escapeHtml(Utils.formatTimestampFull(shape.last_seen)) + '</span></div>';
    }
    html += '</div>';

    // Normalized shape
    html += '<div class="panel-section">';
    html += '<div class="panel-section-title">Query Shape</div>';
    html += '<div class="panel-message" style="user-select:text;cursor:text;font-family:var(--font-mono);font-size:var(--font-size-xs);">' + Utils.escapeHtml(shape.query_shape || '') + '</div>';
    html += '</div>';

    // Example query
    if (shape.example_query) {
      html += '<div class="panel-section">';
      html += '<div class="panel-section-title">Example Query</div>';
      html += '<div class="panel-message" style="user-select:text;cursor:text;font-family:var(--font-mono);font-size:var(--font-size-xs);">' + Utils.escapeHtml(shape.example_query) + '</div>';
      html += '</div>';
    }

    // Explain plan section
    html += '<div class="panel-section">';
    html += '<div class="panel-section-title">Explain Plan</div>';
    var escapedCollection = Utils.escapeHtml(shape.collection_name).replace(/'/g, "\\'");
    var escapedBody = Utils.escapeHtml(shape.example_query || '').replace(/'/g, "\\'").replace(/"/g, '&quot;');
    var escapedOp = Utils.escapeHtml(shape.operation).replace(/'/g, "\\'");
    html += '<button class="panel-summary-btn" onclick="Panel.requestExplain(\'' + escapedCollection + '\', \'' + escapedBody + '\', \'' + escapedOp + '\')">Run Explain Plan</button>';
    html += '<div id="panel-explain-result"></div>';
    html += '</div>';

    content.innerHTML = html;
  }

  function requestExplain(collection, queryBody, operation) {
    var resultEl = document.getElementById('panel-explain-result');
    if (!resultEl) return;

    // Unescape HTML entities back to raw text
    var rawBody = queryBody.replace(/&amp;/g, '&').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#39;/g, "'");

    resultEl.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">Running explain plan...</p>';

    var payload = JSON.stringify({
      collection_name: collection,
      query_body: rawBody,
      operation: operation
    });

    var xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/query-explain', true);
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var result = JSON.parse(this.responseText);
          renderExplainResult(resultEl, result);
        } catch (e) {
          resultEl.innerHTML = '<p style="color:var(--level-error);font-size:var(--font-size-sm);">Error parsing explain result</p>';
        }
      } else {
        try {
          var err = JSON.parse(this.responseText);
          resultEl.innerHTML = '<p style="color:var(--level-warn);font-size:var(--font-size-sm);">' + Utils.escapeHtml(err.error || 'Explain plan failed') + '</p>';
        } catch (e2) {
          resultEl.innerHTML = '<p style="color:var(--level-error);font-size:var(--font-size-sm);">Explain request failed (' + this.status + ')</p>';
        }
      }
    };
    xhr.onerror = function() {
      resultEl.innerHTML = '<p style="color:var(--level-error);font-size:var(--font-size-sm);">Network error</p>';
    };
    xhr.send(payload);
  }

  function renderExplainResult(container, result) {
    var html = '<div style="margin-top:8px;">';

    // Scan type badge
    if (result.is_collection_scan) {
      html += '<span class="query-duration-badge error" style="font-size:11px;padding:2px 10px;margin-right:6px;">COLLSCAN</span>';
    } else {
      html += '<span class="query-duration-badge info" style="font-size:11px;padding:2px 10px;margin-right:6px;">INDEX SCAN</span>';
    }

    // Index name
    if (result.index_used) {
      html += '<span class="query-operation-badge" style="margin-right:6px;">' + Utils.escapeHtml(result.index_used) + '</span>';
    }

    html += '</div>';

    // Stats
    html += '<div style="margin-top:8px;">';
    if (result.docs_examined != null) {
      html += '<div class="panel-field"><span class="panel-field-label">Docs Examined</span>';
      html += '<span class="panel-field-value" style="font-family:var(--font-mono);">' + Utils.formatNumber(result.docs_examined) + '</span></div>';
    }
    if (result.docs_returned != null) {
      html += '<div class="panel-field"><span class="panel-field-label">Docs Returned</span>';
      html += '<span class="panel-field-value" style="font-family:var(--font-mono);">' + Utils.formatNumber(result.docs_returned) + '</span></div>';
    }
    if (result.docs_examined != null && result.docs_returned != null && result.docs_returned > 0) {
      var ratio = (result.docs_examined / result.docs_returned).toFixed(1);
      var ratioClass = ratio > 10 ? 'error' : ratio > 2 ? 'warn' : 'info';
      html += '<div class="panel-field"><span class="panel-field-label">Scan Ratio</span>';
      html += '<span class="panel-field-value"><span class="query-duration-badge ' + ratioClass + '">' + ratio + 'x</span></span></div>';
    }
    if (result.execution_time_ms != null) {
      var execDur = Math.round(result.execution_time_ms);
      var execCls = execDur > 200 ? 'error' : execDur > 50 ? 'warn' : 'info';
      html += '<div class="panel-field"><span class="panel-field-label">Execution Time</span>';
      html += '<span class="panel-field-value"><span class="query-duration-badge ' + execCls + '">' + execDur + 'ms</span></span></div>';
    }

    // Winning plan
    if (result.winning_plan) {
      html += '<div style="margin-top:8px;">';
      html += '<div class="panel-section-title" style="font-size:var(--font-size-xs);">Winning Plan</div>';
      html += '<div class="panel-message" style="user-select:text;cursor:text;font-family:var(--font-mono);font-size:var(--font-size-xs);max-height:200px;overflow-y:auto;">' + Utils.escapeHtml(result.winning_plan) + '</div>';
      html += '</div>';
    }

    html += '</div>';
    container.innerHTML = html;
  }

  return {
    render: render,
    close: close,
    requestSummary: requestSummary,
    navigateToLog: navigateToLog,
    initResize: initResize,
    renderPattern: renderPattern,
    renderQueryDetail: renderQueryDetail,
    renderShapeDetail: renderShapeDetail,
    requestExplain: requestExplain,
  };
})();
