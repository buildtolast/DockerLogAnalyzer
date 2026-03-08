// === Performance Metrics Tab ===
var Perf = (function() {
  var refreshTimer = null;
  var clientMetrics = {
    xhrSearch: [],
    xhrAnalytics: [],
    xhrSummarize: [],
    renderSearch: [],
    renderAnalytics: [],
  };
  var MAX_CLIENT_SAMPLES = 100;

  function init() {
    State.on('perfMetricsChanged', function(data) {
      if (State.state.currentView === 'perf') {
        render(data);
      }
    });
    State.on('aiUsageChanged', function(data) {
      // Always update topbar badge and key indicator regardless of current view
      updateAiBadge(data);
      App.updateAiKeyIndicator(data);
      App.updateAiSettingsModal();
      if (State.state.currentView === 'perf') {
        renderAiUsage(data);
        renderAiHistory(data);
      }
    });
    // Fetch AI usage on startup for the topbar badge
    fetchAiUsage();
  }

  function activate() {
    fetchMetrics();
    fetchAiUsage();
    if (refreshTimer) clearInterval(refreshTimer);
    refreshTimer = setInterval(function() { fetchMetrics(); fetchAiUsage(); }, 5000);
  }

  function deactivate() {
    if (refreshTimer) {
      clearInterval(refreshTimer);
      refreshTimer = null;
    }
  }

  function refresh() {
    fetchMetrics();
    fetchAiUsage();
  }

  function fetchAiUsage() {
    var xhr = new XMLHttpRequest();
    xhr.open('GET', '/api/ai-usage', true);
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var data = JSON.parse(this.responseText);
          State.setAiUsage(data);
        } catch (e) { console.error('AI usage parse error:', e); }
      }
    };
    xhr.send();
  }

  function fetchMetrics() {
    var xhr = new XMLHttpRequest();
    xhr.open('GET', '/api/perf', true);
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var data = JSON.parse(this.responseText);
          State.setPerfMetrics(data);
        } catch (e) { console.error('Perf parse error:', e); }
      }
    };
    xhr.send();
  }

  function render(data) {
    if (!data) return;
    renderCards(data);
    renderLatencyChart(data);
    renderBackendOps(data);
    renderFrontendMetrics();
    updateTimestamp();
  }

  function renderCards(data) {
    var container = document.getElementById('perf-cards');
    if (!container) return;

    var uptime = formatUptime(data.uptime_secs || 0);
    var reqRate = data.total_api_requests > 0 && data.uptime_secs > 0
      ? (data.total_api_requests / data.uptime_secs).toFixed(1) + '/s'
      : '0/s';
    var avgLatency = data.api_search.count > 0
      ? Math.round(data.api_search.avg_ms) + 'ms'
      : '--';
    var p95Latency = data.api_search.count > 0
      ? 'p95: ' + Math.round(data.api_search.p95_ms) + 'ms'
      : '';

    var html = '';
    html += cardHtml('Uptime', uptime, '');
    html += cardHtml('API Requests', Utils.formatNumber(data.total_api_requests), reqRate);
    html += cardHtml('Search Latency', avgLatency, p95Latency);
    html += cardHtml('WS Clients', String(data.ws_client_count), '');
    html += cardHtml('Entries Ingested', Utils.formatNumber(data.entries_ingested), '');
    html += cardHtml('Errors', Utils.formatNumber(data.total_api_errors),
      data.total_api_errors > 0 ? 'error' : '');
    container.innerHTML = html;
  }

  function cardHtml(label, value, trend) {
    var html = '<div class="analytics-card">';
    html += '<span class="card-label">' + Utils.escapeHtml(label) + '</span>';
    html += '<span class="card-value">' + Utils.escapeHtml(String(value)) + '</span>';
    if (trend) {
      var cls = trend === 'error' ? 'spike' : 'normal';
      html += '<span class="card-trend ' + cls + '">' + Utils.escapeHtml(trend) + '</span>';
    }
    html += '</div>';
    return html;
  }

  function renderLatencyChart(data) {
    var container = document.getElementById('perf-latency-svg');
    if (!container) return;

    var series = data.api_latency_series || [];
    if (series.length < 2) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);text-align:center;padding:24px;">Collecting latency data...</p>';
      return;
    }

    var svgW = container.clientWidth || 600;
    var svgH = 120;
    var padL = 48, padR = 12, padT = 8, padB = 24;
    var chartW = svgW - padL - padR;
    var chartH = svgH - padT - padB;

    var maxMs = 1;
    for (var i = 0; i < series.length; i++) {
      if (series[i].duration_ms > maxMs) maxMs = series[i].duration_ms;
    }
    maxMs = Math.ceil(maxMs * 1.1);

    var points = [];
    for (var j = 0; j < series.length; j++) {
      var x = padL + (j / (series.length - 1)) * chartW;
      var y = padT + chartH - (series[j].duration_ms / maxMs) * chartH;
      points.push(Math.round(x) + ',' + Math.round(y));
    }

    var svg = '<svg width="' + svgW + '" height="' + svgH + '">';

    // Grid lines
    for (var g = 0; g <= 4; g++) {
      var gy = padT + (g / 4) * chartH;
      var gv = Math.round(maxMs * (1 - g / 4));
      svg += '<line x1="' + padL + '" y1="' + gy + '" x2="' + (svgW - padR) + '" y2="' + gy + '" stroke="var(--border-light)" stroke-width="0.5" stroke-dasharray="3,3"/>';
      svg += '<text x="' + (padL - 6) + '" y="' + (gy + 3) + '" fill="var(--text-muted)" font-size="9" font-family="var(--font-mono)" text-anchor="end">' + gv + 'ms</text>';
    }

    // Area fill
    var areaPoints = padL + ',' + (padT + chartH) + ' ' + points.join(' ') + ' ' + (padL + chartW) + ',' + (padT + chartH);
    svg += '<polygon points="' + areaPoints + '" fill="var(--accent)" opacity="0.15"/>';

    // Line
    svg += '<polyline points="' + points.join(' ') + '" fill="none" stroke="var(--accent)" stroke-width="1.5"/>';

    // X-axis time labels
    var labelInterval = Math.max(1, Math.floor(series.length / 6));
    for (var li = 0; li < series.length; li += labelInterval) {
      var lx = padL + (li / (series.length - 1)) * chartW;
      var dt = new Date(series[li].at);
      var label = String(dt.getHours()).padStart(2, '0') + ':' + String(dt.getMinutes()).padStart(2, '0');
      svg += '<text x="' + Math.round(lx) + '" y="' + (svgH - 4) + '" fill="var(--text-muted)" font-size="9" font-family="var(--font-mono)" text-anchor="middle">' + label + '</text>';
    }

    svg += '</svg>';
    container.innerHTML = svg;
  }

  function renderBackendOps(data) {
    var container = document.getElementById('perf-ops-table');
    if (!container) return;

    var ops = [
      { name: 'Collector Cycle', op: data.collector_cycle },
      { name: 'MongoDB Insert', op: data.mongodb_insert },
      { name: 'Analytics Compute', op: data.analytics_compute },
      { name: 'Query Detection', op: data.query_detection },
      { name: 'API: Search', op: data.api_search },
      { name: 'API: Summarize', op: data.api_summarize },
      { name: 'API: Analytics', op: data.api_analytics },
      { name: 'API: Insights', op: data.api_insights },
      { name: 'WS Broadcast', op: data.ws_broadcast_time },
    ];

    var html = '<table class="perf-table"><thead><tr>';
    html += '<th>Operation</th><th>Count</th><th>Avg</th><th>p95</th><th>Max</th><th>Last</th>';
    html += '</tr></thead><tbody>';

    var hasData = false;
    for (var i = 0; i < ops.length; i++) {
      var o = ops[i];
      var op = o.op || {};
      if (!op.count || op.count === 0) continue;
      hasData = true;

      html += '<tr>';
      html += '<td>' + Utils.escapeHtml(o.name) + '</td>';
      html += '<td class="perf-num">' + Utils.formatNumber(op.count) + '</td>';
      html += '<td class="perf-num ' + latencyClass(op.avg_ms) + '">' + fmtMs(op.avg_ms) + '</td>';
      html += '<td class="perf-num ' + latencyClass(op.p95_ms) + '">' + fmtMs(op.p95_ms) + '</td>';
      html += '<td class="perf-num ' + latencyClass(op.max_ms) + '">' + fmtMs(op.max_ms) + '</td>';
      html += '<td class="perf-num">' + fmtMs(op.last_ms) + '</td>';
      html += '</tr>';
    }

    html += '</tbody></table>';

    if (!hasData) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">No backend metrics collected yet</p>';
    } else {
      container.innerHTML = html;
    }
  }

  function renderFrontendMetrics() {
    var container = document.getElementById('perf-frontend-table');
    if (!container) return;

    var clientOps = [
      { name: 'XHR: Search', samples: clientMetrics.xhrSearch },
      { name: 'XHR: Analytics', samples: clientMetrics.xhrAnalytics },
      { name: 'XHR: Summarize', samples: clientMetrics.xhrSummarize },
      { name: 'Render: Search Table', samples: clientMetrics.renderSearch },
      { name: 'Render: Analytics', samples: clientMetrics.renderAnalytics },
    ];

    var entries = [];
    for (var ci = 0; ci < clientOps.length; ci++) {
      var co = clientOps[ci];
      if (co.samples.length === 0) continue;
      var csum = 0, cmax = 0;
      for (var ck = 0; ck < co.samples.length; ck++) {
        csum += co.samples[ck];
        if (co.samples[ck] > cmax) cmax = co.samples[ck];
      }
      entries.push({
        name: co.name,
        count: co.samples.length,
        avg: csum / co.samples.length,
        max: cmax,
      });
    }

    if (entries.length === 0) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">No frontend metrics collected yet</p>';
      return;
    }

    var html = '<table class="perf-table"><thead><tr>';
    html += '<th>Operation</th><th>Count</th><th>Avg</th><th>Max</th>';
    html += '</tr></thead><tbody>';
    for (var ei = 0; ei < entries.length; ei++) {
      var e = entries[ei];
      html += '<tr>';
      html += '<td>' + Utils.escapeHtml(e.name) + '</td>';
      html += '<td class="perf-num">' + e.count + '</td>';
      html += '<td class="perf-num">' + fmtMs(e.avg) + '</td>';
      html += '<td class="perf-num">' + fmtMs(e.max) + '</td>';
      html += '</tr>';
    }
    html += '</tbody></table>';
    container.innerHTML = html;
  }

  function recordXhr(category, durationMs) {
    var key = 'xhr' + category;
    if (!clientMetrics[key]) return;
    clientMetrics[key].push(durationMs);
    if (clientMetrics[key].length > MAX_CLIENT_SAMPLES) clientMetrics[key].shift();
  }

  function recordRender(category, durationMs) {
    var key = 'render' + category;
    if (!clientMetrics[key]) return;
    clientMetrics[key].push(durationMs);
    if (clientMetrics[key].length > MAX_CLIENT_SAMPLES) clientMetrics[key].shift();
  }

  function fmtMs(v) {
    if (v == null || v === 0) return '--';
    if (v < 1) return '<1ms';
    if (v < 1000) return Math.round(v) + 'ms';
    return (v / 1000).toFixed(1) + 's';
  }

  function latencyClass(ms) {
    if (ms > 500) return 'perf-slow';
    if (ms > 100) return 'perf-warn';
    if (ms > 0) return 'perf-good';
    return '';
  }

  function formatUptime(secs) {
    if (secs < 60) return secs + 's';
    if (secs < 3600) return Math.floor(secs / 60) + 'm ' + (secs % 60) + 's';
    if (secs < 86400) return Math.floor(secs / 3600) + 'h ' + Math.floor((secs % 3600) / 60) + 'm';
    return Math.floor(secs / 86400) + 'd ' + Math.floor((secs % 86400) / 3600) + 'h';
  }

  function updateTimestamp() {
    var el = document.getElementById('perf-updated');
    if (el) {
      var now = new Date();
      el.textContent = 'Updated ' + now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
    }
  }

  // ─── AI Usage Rendering ───────────────────────────────────

  function updateAiBadge(data) {
    var badge = document.getElementById('ai-usage-badge');
    var modelSelect = document.getElementById('ai-model-select');
    if (!badge) return;

    if (data && (data.total_requests > 0 || data.available_models)) {
      badge.style.display = '';
      var totalTokens = (data.total_input_tokens || 0) + (data.total_output_tokens || 0);
      badge.innerHTML = '<span class="ai-badge-cost">$' + (data.total_cost_usd || 0).toFixed(4) + '</span>'
        + ' <span class="ai-badge-tokens">' + Utils.formatNumber(totalTokens) + ' tok</span>';
      badge.title = data.total_requests + ' API calls, ' + Utils.formatNumber(totalTokens) + ' tokens, est. $' + (data.total_cost_usd || 0).toFixed(4);
    }

    // Populate model selector
    if (modelSelect && data && data.available_models) {
      modelSelect.style.display = '';
      var currentModel = data.current_model || '';
      var html = '';
      for (var i = 0; i < data.available_models.length; i++) {
        var m = data.available_models[i];
        var sel = (m.id === currentModel) ? ' selected' : '';
        html += '<option value="' + Utils.escapeHtml(m.id) + '"' + sel + '>' + Utils.escapeHtml(m.name) + ' ($' + m.input_price + '/$' + m.output_price + ')</option>';
      }
      modelSelect.innerHTML = html;
    }
  }

  function renderAiUsage(data) {
    var container = document.getElementById('perf-ai-usage');
    if (!container) return;

    if (!data || data.total_requests === 0) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">No AI API calls yet</p>';
      return;
    }

    var totalTokens = Utils.formatNumber(data.total_input_tokens + data.total_output_tokens);
    var modelName = data.current_model || 'unknown';
    // Find display name
    if (data.available_models) {
      for (var i = 0; i < data.available_models.length; i++) {
        if (data.available_models[i].id === data.current_model) {
          modelName = data.available_models[i].name;
          break;
        }
      }
    }

    var html = '<table class="perf-table"><thead><tr>';
    html += '<th>Model</th><th>Requests</th><th>Input Tokens</th><th>Output Tokens</th><th>Total Tokens</th><th>Est. Cost</th>';
    html += '</tr></thead><tbody><tr>';
    html += '<td>' + Utils.escapeHtml(modelName) + '</td>';
    html += '<td class="perf-num">' + Utils.formatNumber(data.total_requests) + '</td>';
    html += '<td class="perf-num">' + Utils.formatNumber(data.total_input_tokens) + '</td>';
    html += '<td class="perf-num">' + Utils.formatNumber(data.total_output_tokens) + '</td>';
    html += '<td class="perf-num">' + totalTokens + '</td>';
    html += '<td class="perf-num" style="color:var(--level-warn);">$' + data.total_cost_usd.toFixed(4) + '</td>';
    html += '</tr></tbody></table>';
    container.innerHTML = html;
  }

  function renderAiHistory(data) {
    var container = document.getElementById('perf-ai-history');
    if (!container) return;

    if (!data || !data.recent_history || data.recent_history.length === 0) {
      container.innerHTML = '<p style="color:var(--text-muted);font-size:var(--font-size-sm);">No API call history</p>';
      return;
    }

    var html = '<table class="perf-table"><thead><tr>';
    html += '<th>Time</th><th>Model</th><th>In</th><th>Out</th><th>Cost</th><th>App</th>';
    html += '</tr></thead><tbody>';

    var history = data.recent_history;
    for (var i = history.length - 1; i >= 0; i--) {
      var h = history[i];
      var dt = new Date(h.timestamp);
      var time = dt.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
      var date = dt.toLocaleDateString([], { month: 'short', day: 'numeric' });
      // Short model name
      var shortModel = h.model || '';
      if (shortModel.indexOf('haiku') >= 0) shortModel = 'Haiku';
      else if (shortModel.indexOf('sonnet') >= 0) shortModel = 'Sonnet';
      else if (shortModel.indexOf('opus') >= 0) shortModel = 'Opus';

      html += '<tr>';
      html += '<td style="white-space:nowrap;">' + date + ' ' + time + '</td>';
      html += '<td>' + Utils.escapeHtml(shortModel) + '</td>';
      html += '<td class="perf-num">' + Utils.formatNumber(h.input_tokens) + '</td>';
      html += '<td class="perf-num">' + Utils.formatNumber(h.output_tokens) + '</td>';
      html += '<td class="perf-num">$' + h.cost_usd.toFixed(4) + '</td>';
      html += '<td style="color:var(--text-muted);">' + Utils.escapeHtml(h.app || '') + '</td>';
      html += '</tr>';
    }

    html += '</tbody></table>';
    container.innerHTML = html;
  }

  return {
    init: init,
    activate: activate,
    deactivate: deactivate,
    refresh: refresh,
    render: render,
    recordXhr: recordXhr,
    recordRender: recordRender,
    fetchAiUsage: fetchAiUsage,
  };
})();
