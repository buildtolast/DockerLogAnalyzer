// === Proactive Insights ===
var Insights = (function() {
  var container = null;
  var refreshTimer = null;
  var lastInsights = [];
  var suppressedExpanded = false;
  var exploredTitle = null; // tracks the currently explored insight title

  function init() {
    container = document.getElementById('insights-bar');
    if (!container) return;

    // Fetch insights when we first connect and have analytics
    State.on('analyticsChanged', function() {
      fetch();
    });

    // Re-render when suppression list changes
    State.on('suppressedChanged', function() {
      render(lastInsights);
    });

    // Also fetch on initial load after a short delay
    setTimeout(fetch, 3000);

    // Periodic refresh every 60s
    refreshTimer = setInterval(fetch, 60000);
  }

  function fetch() {
    var xhr = new XMLHttpRequest();
    xhr.open('GET', '/api/insights', true);
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var insights = JSON.parse(this.responseText);
          lastInsights = insights;
          render(insights);
        } catch (e) {
          console.error('Insights parse error:', e);
        }
      }
    };
    xhr.send();
  }

  // Generate a stable, granular key for each insight.
  // Each key uniquely identifies ONE specific pattern — no mixing.
  // Keys are more stable than titles because they strip the truncated tail
  // that the backend may regenerate with different example text.
  function insightKey(insight) {
    var title = insight.title || '';
    var source = insight.source || '';

    // Pattern-based insights: type + source + first 40 chars of pattern text
    // This is granular (different errors = different keys) but stable
    // (same error with slightly different trailing text = same key)
    if (title.indexOf('Repeated error: ') === 0) {
      return 'RE|' + source + '|' + title.substring(16, 56);
    }
    if (title.indexOf('Warning cluster: ') === 0) {
      return 'WC|' + source + '|' + title.substring(17, 57);
    }
    // Source-based insights already have unique-per-source titles
    // "High error rate in web-app" is always the same for web-app
    // "Anomaly detected in api-server" is always the same for api-server
    return title;
  }

  // Check if an insight is suppressed — uses key-based matching for stability
  // while keeping exact title match for backward compat with old suppressed entries
  function isSuppressed(insight) {
    var suppressed = State.state.suppressed;
    var key = insightKey(insight);
    for (var i = 0; i < suppressed.length; i++) {
      // Key match (stable, granular)
      if (suppressed[i].key && suppressed[i].key === key) return true;
      // Exact title match (backward compat for entries without key)
      if (suppressed[i].title === insight.title) return true;
    }
    return false;
  }

  function render(insights) {
    if (!container) return;

    var suppressed = State.state.suppressed;
    var activeInsights = [];

    // Separate active vs suppressed insights
    if (insights && insights.length > 0) {
      for (var i = 0; i < insights.length; i++) {
        if (!isSuppressed(insights[i])) {
          activeInsights.push({ insight: insights[i], originalIndex: i });
        }
      }
    }

    var totalSuppressed = suppressed.length;

    if (activeInsights.length === 0 && totalSuppressed === 0) {
      container.style.display = 'none';
      return;
    }

    container.style.display = '';

    var html = '';

    // Wrapping grid of insight cards — each card is clickable to explore
    if (activeInsights.length > 0) {
      html += '<div class="insights-grid">';
      for (var j = 0; j < activeInsights.length; j++) {
        var ins = activeInsights[j].insight;
        var idx = activeInsights[j].originalIndex;
        var severityCls = 'insight-' + ins.severity;
        var icon = ins.severity === 'critical' ? '&#9888;'
                 : ins.severity === 'warning' ? '&#9888;'
                 : '&#10003;';

        html += '<div class="insight-card ' + severityCls + '" onclick="Insights.explore(' + idx + ')">';
        html += '<div class="insight-header">';
        html += '<span class="insight-icon">' + icon + '</span>';
        html += '<span class="insight-title">' + Utils.escapeHtml(ins.title) + '</span>';
        html += '</div>';
        html += '<div class="insight-desc">' + Utils.escapeHtml(ins.description) + '</div>';
        html += '<div class="insight-actions">';

        // "Summarize" button — triggers narrative summary for this insight
        if (ins.source) {
          html += '<button class="insight-action-btn insight-action-summarize" onclick="event.stopPropagation();Insights.summarize(' + idx + ')">Summarize</button>';
        }

        // "Suppress" button (right-aligned via margin-left: auto in CSS)
        html += '<button class="insight-action-btn insight-action-suppress" onclick="event.stopPropagation();Insights.suppress(' + idx + ')" title="Suppress this insight">Suppress</button>';

        html += '</div>';
        html += '</div>';
      }
      html += '</div>';
    }

    // Suppressed patterns management section (grouped)
    if (totalSuppressed > 0) {
      var groups = groupSuppressed(suppressed);

      html += '<div class="suppressed-section">';
      html += '<div class="suppressed-header">';
      html += '<button class="suppressed-toggle" onclick="Insights.toggleSuppressedList()">';
      html += '<span class="suppressed-toggle-icon' + (suppressedExpanded ? ' expanded' : '') + '">&#9656;</span>';
      html += 'Suppressed (' + groups.length + (groups.length !== totalSuppressed ? ' groups, ' + totalSuppressed + ' rules' : '') + ')';
      html += '</button>';
      html += '<label class="suppress-persist-toggle" onclick="event.stopPropagation()" title="When enabled, suppressed patterns are remembered across application restarts">';
      html += '<input type="checkbox" ' + (State.state.suppressPersist ? 'checked' : '') + ' onchange="Insights.togglePersist(this.checked)">';
      html += '<span>Remember</span>';
      html += '</label>';
      html += '</div>';

      if (suppressedExpanded) {
        html += '<div class="suppressed-list">';
        for (var k = 0; k < groups.length; k++) {
          var grp = groups[k];
          html += '<div class="suppressed-group">';
          html += '<div class="suppressed-item">';

          // Type icon
          var typeIcon = grp.type === 'pattern' ? '&#xd7;' : grp.type === 'error' ? '&#9888;' : grp.type === 'warning' ? '&#9888;' : '&#8226;';
          var typeClass = grp.type === 'error' ? ' sup-type-error' : grp.type === 'warning' ? ' sup-type-warning' : '';
          html += '<span class="suppressed-type-icon' + typeClass + '">' + typeIcon + '</span>';

          // Title
          html += '<span class="suppressed-item-title" title="' + Utils.escapeHtml(grp.displayTitle) + '">' + Utils.escapeHtml(grp.displayTitle) + '</span>';

          // Source badges (if multiple sources)
          if (grp.sources.length > 0) {
            for (var si = 0; si < grp.sources.length; si++) {
              html += '<span class="suppressed-source-badge" style="color:' + Utils.sourceColor(grp.sources[si]) + ';border-color:' + Utils.sourceColor(grp.sources[si]) + '">' + Utils.escapeHtml(grp.sources[si]) + '</span>';
            }
          }

          // Count badge if group has multiple entries
          if (grp.items.length > 1) {
            html += '<span class="suppressed-count-badge">&times;' + grp.items.length + '</span>';
          }

          // Timestamp (most recent)
          if (grp.latestAt) {
            var dt = new Date(grp.latestAt);
            html += '<span class="suppressed-item-time">' + dt.toLocaleDateString() + ' ' + dt.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) + '</span>';
          }

          // Restore button — restores all items in the group
          html += '<button class="suppressed-restore-btn" onclick="Insights.unsuppressGroup(' + k + ')">Restore</button>';
          html += '</div>';
          html += '</div>';
        }
        html += '</div>';
      }

      html += '</div>';
    }

    container.innerHTML = html;
  }

  // Suppress an insight by its index in lastInsights
  function suppress(index) {
    if (index < 0 || index >= lastInsights.length) return;
    var ins = lastInsights[index];
    suppressInsight(ins);
  }

  // Suppress an insight object — stores both title and stable key
  function suppressInsight(insight) {
    var suppressed = State.state.suppressed.slice(); // copy
    var key = insightKey(insight);

    // Check if already suppressed (by key or title)
    for (var i = 0; i < suppressed.length; i++) {
      if ((suppressed[i].key && suppressed[i].key === key) || suppressed[i].title === insight.title) return;
    }

    suppressed.push({
      title: insight.title,
      key: key,
      source: insight.source || '',
      suppressed_at: new Date().toISOString(),
    });

    State.setSuppressed(suppressed);

    // If suppressing the currently explored insight, clear explore filters
    if (exploredTitle && exploredTitle === insight.title) {
      exploredTitle = null;
      Search.clear();
    }
    // render() will be called via the suppressedChanged event
  }

  // Suppress by exact title string (used from overlay and external callers)
  // Tries to find the matching insight for key generation, falls back to title-only
  function suppressByTitle(title) {
    // Try to find the insight object for key generation
    for (var i = 0; i < lastInsights.length; i++) {
      if (lastInsights[i].title === title) {
        suppressInsight(lastInsights[i]);
        return;
      }
    }
    // Fallback: suppress by title only (no insight object available)
    var suppressed = State.state.suppressed.slice();
    for (var j = 0; j < suppressed.length; j++) {
      if (suppressed[j].title === title) return;
    }
    suppressed.push({
      title: title,
      key: title, // use title as key when no insight object
      suppressed_at: new Date().toISOString(),
    });
    State.setSuppressed(suppressed);

    if (exploredTitle && exploredTitle === title) {
      exploredTitle = null;
      Search.clear();
    }
  }

  // ─── Smart grouping for suppressed list ─────────────────
  var cachedGroups = []; // for unsuppressGroup access

  function groupSuppressed(suppressed) {
    var groups = [];
    var groupMap = {}; // groupKey → index in groups[]

    for (var i = 0; i < suppressed.length; i++) {
      var sup = suppressed[i];
      var gk = suppressedGroupKey(sup);

      if (groupMap.hasOwnProperty(gk)) {
        var grp = groups[groupMap[gk]];
        grp.items.push(i);
        if (sup.source && grp.sources.indexOf(sup.source) < 0) {
          grp.sources.push(sup.source);
        }
        // Track most recent
        if (sup.suppressed_at && sup.suppressed_at > grp.latestAt) {
          grp.latestAt = sup.suppressed_at;
        }
      } else {
        var type = 'other';
        var key = sup.key || '';
        if (key.indexOf('PAT|') === 0 || sup.pattern) type = 'pattern';
        else if (key.indexOf('RE|') === 0 || (sup.title && sup.title.indexOf('Repeated error: ') === 0)) type = 'error';
        else if (key.indexOf('WC|') === 0 || (sup.title && sup.title.indexOf('Warning cluster: ') === 0)) type = 'warning';
        else if (sup.title && (sup.title.indexOf('High error rate') === 0 || sup.title.indexOf('Anomaly detected') === 0)) type = 'source';

        groupMap[gk] = groups.length;
        groups.push({
          groupKey: gk,
          displayTitle: suppressedDisplayTitle(sup),
          type: type,
          items: [i], // indices into suppressed[]
          sources: sup.source ? [sup.source] : [],
          latestAt: sup.suppressed_at || '',
        });
      }
    }

    cachedGroups = groups;
    return groups;
  }

  // Extract a grouping key — same pattern across different sources → same key
  function suppressedGroupKey(sup) {
    // PAT| entries: group by the normalized .pattern field
    if (sup.pattern) {
      return 'P:' + sup.pattern;
    }
    var key = sup.key || '';
    // RE| entries: group by the pattern text portion (strip source)
    if (key.indexOf('RE|') === 0) {
      var parts = key.split('|');
      return 'RE:' + (parts.length >= 3 ? parts.slice(2).join('|') : key);
    }
    // WC| entries: group by the pattern text portion (strip source)
    if (key.indexOf('WC|') === 0) {
      var parts2 = key.split('|');
      return 'WC:' + (parts2.length >= 3 ? parts2.slice(2).join('|') : key);
    }
    // Everything else: group by title
    return 'T:' + (sup.title || '');
  }

  // Clean display title — strip prefixes like "Pattern: ", "Repeated error: "
  function suppressedDisplayTitle(sup) {
    var title = sup.title || '';
    if (title.indexOf('Pattern: ') === 0) return title.substring(9);
    if (title.indexOf('Repeated error: ') === 0) return title.substring(16);
    if (title.indexOf('Warning cluster: ') === 0) return title.substring(17);
    return title;
  }

  // Unsuppress by index in the suppressed list
  function unsuppress(index) {
    var suppressed = State.state.suppressed.slice();
    if (index < 0 || index >= suppressed.length) return;

    suppressed.splice(index, 1);
    State.setSuppressed(suppressed);
    // render() will be called via the suppressedChanged event
  }

  // Unsuppress an entire group (remove all items in the group)
  function unsuppressGroup(groupIndex) {
    if (groupIndex < 0 || groupIndex >= cachedGroups.length) return;
    var grp = cachedGroups[groupIndex];
    var suppressed = State.state.suppressed.slice();

    // Remove indices in reverse order to preserve earlier indices
    var indices = grp.items.slice().sort(function(a, b) { return b - a; });
    for (var i = 0; i < indices.length; i++) {
      suppressed.splice(indices[i], 1);
    }

    State.setSuppressed(suppressed);
  }

  function toggleSuppressedList() {
    suppressedExpanded = !suppressedExpanded;
    render(lastInsights);
  }

  function togglePersist(checked) {
    State.setSuppressPersist(checked);
  }

  function explore(index) {
    if (index < 0 || index >= lastInsights.length) return;
    var ins = lastInsights[index];

    // Track the explored insight
    exploredTitle = ins.title;

    // Set search filters based on the insight
    if (ins.suggested_query) {
      State.state.searchQuery = ins.suggested_query;
      var searchInput = document.getElementById('search-input');
      if (searchInput) searchInput.value = ins.suggested_query;
    } else {
      State.state.searchQuery = '';
      var searchInput2 = document.getElementById('search-input');
      if (searchInput2) searchInput2.value = '';
    }

    if (ins.suggested_level) {
      State.state.searchLevel = ins.suggested_level;
      var levelFilter = document.getElementById('level-filter');
      if (levelFilter) levelFilter.value = ins.suggested_level;
    }

    if (ins.source) {
      State.state.searchSource = ins.source;
      var sourceFilter = document.getElementById('source-filter');
      if (sourceFilter) sourceFilter.value = ins.source;
    }

    State.state.searchTimeRange = '1h';
    var timeFilter = document.getElementById('time-filter');
    if (timeFilter) timeFilter.value = '1h';

    State.state.searchPage = 1;

    // Show a dismissible filter chip in search bar
    var chips = document.getElementById('filter-chips');
    if (chips) {
      var shortTitle = ins.title.length > 40 ? ins.title.substring(0, 40) + '...' : ins.title;
      chips.innerHTML = '<span class="explore-chip" onclick="Insights.clearExplore()" title="Click to clear explore filter">&times; ' + Utils.escapeHtml(shortTitle) + '</span>';
    }

    // Switch to search view and execute
    State.setView('search');
    Search.execute();
  }

  function clearExplore() {
    exploredTitle = null;
    Search.clear();
  }

  function summarize(index) {
    if (index < 0 || index >= lastInsights.length) return;
    var ins = lastInsights[index];

    // Show loading overlay immediately
    showSummaryOverlay(null, ins);

    var now = new Date();
    var oneHourAgo = new Date(now.getTime() - 3600000);

    var payload = {
      from: oneHourAgo.toISOString(),
      to: now.toISOString(),
    };
    if (ins.source) payload.sources = [ins.source];
    if (ins.suggested_query) payload.query = ins.suggested_query;

    var xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/summarize', true);
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var result = JSON.parse(this.responseText);
          showSummaryOverlay(result, ins);
        } catch (e) {
          console.error('Summary parse error:', e);
          showSummaryOverlay({ summary_text: 'Error parsing summary response.' }, ins);
        }
      } else {
        var errMsg = 'Summary request failed (HTTP ' + this.status + ').';
        try {
          var errBody = JSON.parse(this.responseText);
          if (errBody.error) errMsg += '\n\n' + errBody.error;
        } catch (_) {}
        showSummaryOverlay({ summary_text: errMsg }, ins);
      }
    };
    xhr.onerror = function() {
      showSummaryOverlay({ summary_text: 'Network error — could not reach the server.' }, ins);
    };
    xhr.send(JSON.stringify(payload));
  }

  function showSummaryOverlay(result, insight) {
    // Remove existing overlay if present
    var existing = document.getElementById('insight-summary-overlay');
    if (existing) existing.remove();

    var overlay = document.createElement('div');
    overlay.id = 'insight-summary-overlay';
    overlay.className = 'insight-overlay';

    // Escape the title for use in onclick attribute
    var escapedTitle = Utils.escapeHtml(insight.title).replace(/'/g, "\\'").replace(/"/g, '&quot;');

    var html = '<div class="insight-overlay-content">';
    html += '<div class="insight-overlay-header">';
    html += '<h3>' + Utils.escapeHtml(insight.title) + ' — Summary</h3>';
    html += '<div>';
    html += '<button class="insight-overlay-suppress" onclick="Insights.suppressByTitle(\'' + escapedTitle + '\');Insights.closeOverlay();" title="Suppress this insight">Suppress</button>';
    html += '<button class="panel-close-btn" onclick="Insights.closeOverlay()">&times;</button>';
    html += '</div>';
    html += '</div>';

    // Loading state
    if (!result) {
      html += '<div class="panel-summary-text">';
      html += '<p style="color:var(--text-muted);">Generating summary...</p>';
      html += '</div>';
      html += '</div>';
      overlay.innerHTML = html;
      overlay.addEventListener('click', function(e) {
        if (e.target === overlay) Insights.closeOverlay();
      });
      document.body.appendChild(overlay);
      return;
    }

    // Render narrative text
    var text = result.summary_text || 'No summary available';
    var paragraphs = text.split('\n\n');
    html += '<div class="panel-summary-text">';
    for (var i = 0; i < paragraphs.length; i++) {
      html += '<p>' + paragraphs[i].replace(/\n/g, '<br>') + '</p>';
    }
    html += '</div>';

    // Render references
    var refs = result.references || [];
    if (refs.length > 0) {
      html += '<div class="panel-summary-refs">';
      html += '<div class="panel-section-title" style="margin-top:8px;font-size:var(--font-size-xs);">Jump to related logs</div>';
      for (var j = 0; j < refs.length; j++) {
        var ref = refs[j];
        var ts = ref.timestamp || '';
        var shortTs = ts.substring(11, 19);
        var levelCls = Utils.levelClass(ref.level || 'UNKNOWN');
        html += '<div class="summary-ref-link" onclick="Panel.navigateToLog(\'' + Utils.escapeHtml(ts) + '\', \'' + Utils.escapeHtml(ref.source) + '\');Insights.closeOverlay();">';
        html += '<span class="level-badge ' + levelCls + '" style="font-size:9px;padding:1px 4px;">' + Utils.escapeHtml(ref.level) + '</span> ';
        html += '<span style="color:var(--text-muted);font-size:var(--font-size-xs);">' + shortTs + '</span> ';
        html += '<span style="color:' + Utils.sourceColor(ref.source || '') + ';font-size:var(--font-size-xs);">' + Utils.escapeHtml(ref.source) + '</span> ';
        html += '<span style="font-size:var(--font-size-xs);">' + Utils.escapeHtml(ref.message) + '</span>';
        html += '</div>';
      }
      html += '</div>';
    }

    html += '<div style="margin-top:12px;text-align:right;">';
    html += '<span style="color:var(--text-muted);font-size:var(--font-size-xs);">Analyzed ' + (result.log_count_analyzed || 0) + ' log entries</span>';
    html += '</div>';
    html += '</div>';

    overlay.innerHTML = html;

    // Close on backdrop click
    overlay.addEventListener('click', function(e) {
      if (e.target === overlay) Insights.closeOverlay();
    });

    document.body.appendChild(overlay);
  }

  function closeOverlay() {
    var overlay = document.getElementById('insight-summary-overlay');
    if (overlay) overlay.remove();
  }

  return {
    init: init,
    fetch: fetch,
    explore: explore,
    summarize: summarize,
    suppress: suppress,
    suppressInsight: suppressInsight,
    suppressByTitle: suppressByTitle,
    unsuppress: unsuppress,
    unsuppressGroup: unsuppressGroup,
    toggleSuppressedList: toggleSuppressedList,
    togglePersist: togglePersist,
    showSummaryOverlay: showSummaryOverlay,
    clearExplore: clearExplore,
    closeOverlay: closeOverlay,
  };
})();
