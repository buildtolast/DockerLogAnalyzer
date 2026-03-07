// === MongoDB Queries Tab ===
var Queries = (function() {

  function fetchAndRender() {
    var xhr = new XMLHttpRequest();
    xhr.open('GET', '/api/query-analytics?hours=1', true);
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var data = JSON.parse(this.responseText);
          render(data);
        } catch (e) { console.error('Query analytics parse error:', e); }
      }
    };
    xhr.send();
  }

  function render(data) {
    renderCards(data);
    renderSlowQueries(data.recent_slow || []);
    renderCollectionBreakdown(data.collection_breakdown || []);
    renderOperationBreakdown(data.operation_breakdown || []);
  }

  function renderCards(data) {
    var container = document.getElementById('query-cards');
    if (!container) return;

    if (!data || data.total_queries === 0) {
      container.innerHTML = '<div class="empty-state"><p>No MongoDB queries detected yet</p><p class="empty-hint">Queries will appear when your applications log MongoDB driver debug output</p></div>';
      return;
    }

    var html = '';
    html += queryCardHtml('Total Queries', data.total_queries, '',
      data.queries_per_sec > 0 ? Utils.formatRate(data.queries_per_sec) : '0/s');
    html += queryCardHtml('Slow Queries', data.slow_queries, data.slow_queries > 0 ? 'error' : '',
      data.slow_queries > 0 ? '> 100ms' : '');
    html += queryCardHtml('Avg Duration', Math.round(data.avg_duration_ms) + 'ms', durationClass(data.avg_duration_ms), '');
    html += queryCardHtml('Collections', (data.collection_breakdown || []).length, 'info', '');
    container.innerHTML = html;
  }

  function queryCardHtml(label, value, levelClass, trend) {
    var valueClass = levelClass ? ' ' + levelClass : '';
    var html = '<div class="analytics-card">';
    html += '<span class="card-label">' + Utils.escapeHtml(label) + '</span>';
    html += '<span class="card-value' + valueClass + '">' + (typeof value === 'number' ? Utils.formatNumber(value) : Utils.escapeHtml(String(value))) + '</span>';
    if (trend) {
      html += '<span class="card-trend normal">' + Utils.escapeHtml(trend) + '</span>';
    }
    html += '</div>';
    return html;
  }

  function durationClass(ms) {
    if (ms > 200) return 'error';
    if (ms > 50) return 'warn';
    return 'info';
  }

  function renderSlowQueries(queries) {
    var container = document.getElementById('slow-query-list');
    if (!container) return;

    if (!queries || queries.length === 0) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">No slow queries detected</p>';
      return;
    }

    var html = '';
    for (var i = 0; i < queries.length; i++) {
      var q = queries[i];
      var dur = q.duration_ms != null ? Math.round(q.duration_ms) : 0;
      var durCls = durationClass(dur);
      var ts = q.timestamp ? new Date(q.timestamp).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' }) : '';

      html += '<div class="pattern-item" onclick="Queries.showQueryDetail(' + i + ')">';
      html += '<span class="query-duration-badge ' + durCls + '">' + dur + 'ms</span>';
      html += '<span class="query-operation-badge">' + Utils.escapeHtml(q.operation) + '</span>';
      html += '<span class="pattern-source" style="color:' + Utils.sourceColor(q.collection_name) + '">' + Utils.escapeHtml(q.collection_name) + '</span>';
      html += '<span class="pattern-text">' + Utils.escapeHtml(truncateQuery(q.query_text, 120)) + '</span>';
      if (ts) {
        html += '<span class="pattern-count" style="font-size:10px;color:var(--text-muted)">' + ts + '</span>';
      }
      html += '</div>';
    }

    container.innerHTML = html;
    // Cache for detail view
    cachedSlowQueries = queries;
  }

  var cachedSlowQueries = [];

  function showQueryDetail(index) {
    if (index < 0 || index >= cachedSlowQueries.length) return;
    var q = cachedSlowQueries[index];
    Panel.renderQueryDetail(q);
  }

  function truncateQuery(text, max) {
    if (!text) return '';
    if (text.length <= max) return text;
    return text.substring(0, max) + '...';
  }

  function renderCollectionBreakdown(collections) {
    var container = document.getElementById('collection-breakdown');
    if (!container) return;

    if (!collections || collections.length === 0) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">No collections found</p>';
      return;
    }

    // Sort by count descending
    collections.sort(function(a, b) { return (b.count || 0) - (a.count || 0); });

    var maxCount = collections.length > 0 ? (collections[0].count || 1) : 1;
    var html = '';

    for (var i = 0; i < collections.length; i++) {
      var c = collections[i];
      var pct = maxCount > 0 ? ((c.count || 0) / maxCount * 100) : 0;
      var avgDur = Math.round(c.avg_duration_ms || 0);
      var durCls = durationClass(avgDur);

      html += '<div class="source-bar-item">';
      html += '<span class="source-bar-name" style="color:' + Utils.sourceColor(c.collection) + '">' + Utils.escapeHtml(c.collection) + '</span>';
      html += '<div class="source-bar-track"><div class="source-bar-fill query-fill" style="width:' + pct + '%;background:var(--accent)"></div></div>';
      html += '<span class="source-bar-count">' + Utils.formatNumber(c.count) + '</span>';
      html += '<span class="query-duration-badge ' + durCls + '" style="font-size:9px;padding:1px 4px">' + avgDur + 'ms</span>';
      if (c.slow_count > 0) {
        html += '<span class="source-suppressed-badge" style="color:var(--level-error);border-color:var(--level-error)">' + c.slow_count + ' slow</span>';
      }
      html += '</div>';
    }

    container.innerHTML = html;
  }

  function renderOperationBreakdown(operations) {
    var container = document.getElementById('operation-breakdown');
    if (!container) return;

    if (!operations || operations.length === 0) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">No operations found</p>';
      return;
    }

    var opColors = {
      'find': 'var(--level-info)',
      'insert': 'var(--success, #2ecc71)',
      'update': 'var(--level-warn)',
      'delete': 'var(--level-error)',
      'aggregate': '#9b59b6',
      'count': 'var(--text-muted)',
      'distinct': 'var(--text-muted)',
    };

    var maxCount = operations.length > 0 ? (operations[0].count || 1) : 1;
    var html = '';

    for (var i = 0; i < operations.length; i++) {
      var op = operations[i];
      var pct = maxCount > 0 ? ((op.count || 0) / maxCount * 100) : 0;
      var color = opColors[op.operation] || 'var(--text-muted)';

      html += '<div class="source-bar-item">';
      html += '<span class="source-bar-name" style="color:' + color + '">' + Utils.escapeHtml(op.operation) + '</span>';
      html += '<div class="source-bar-track"><div class="source-bar-fill" style="width:' + pct + '%;background:' + color + '"></div></div>';
      html += '<span class="source-bar-count">' + Utils.formatNumber(op.count) + '</span>';
      html += '</div>';
    }

    container.innerHTML = html;
  }

  return {
    fetchAndRender: fetchAndRender,
    render: render,
    showQueryDetail: showQueryDetail,
  };
})();
