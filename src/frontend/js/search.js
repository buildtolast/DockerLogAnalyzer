// === Search Logic ===
var Search = (function() {
  var currentRequest = null;

  function buildQueryParams() {
    var params = [];
    var q = State.state.searchQuery;
    if (q) params.push('q=' + encodeURIComponent(q));

    var level = State.state.searchLevel;
    if (level) params.push('level=' + encodeURIComponent(level));

    // Send excluded sources as comma-separated list
    var excluded = App.getExcludedSources ? App.getExcludedSources() : [];
    if (excluded.length > 0) {
      params.push('exclude_sources=' + encodeURIComponent(excluded.join(',')));
    }

    var timeRange = State.state.searchTimeRange;
    if (timeRange) {
      var fromDate = Utils.timeRangeToDate(timeRange);
      if (fromDate) params.push('from=' + encodeURIComponent(fromDate.toISOString()));
    }

    params.push('page=' + State.state.searchPage);
    params.push('limit=50');

    return params.join('&');
  }

  function execute() {
    // Abort previous request
    if (currentRequest) {
      currentRequest.abort();
    }

    var params = buildQueryParams();
    var url = '/api/logs?' + params;

    var t0 = performance.now();
    currentRequest = new XMLHttpRequest();
    currentRequest.open('GET', url, true);
    currentRequest.setRequestHeader('Accept', 'application/json');

    currentRequest.onload = function() {
      Perf.recordXhr('Search', performance.now() - t0);
      currentRequest = null;
      if (this.status === 200) {
        try {
          var result = JSON.parse(this.responseText);
          State.setSearchResults(result);
        } catch (e) {
          console.error('Search response parse error:', e);
        }
      } else {
        console.error('Search request failed:', this.status);
      }
    };

    currentRequest.onerror = function() {
      currentRequest = null;
      console.error('Search request error');
    };

    currentRequest.send();
  }

  var debouncedExecute = Utils.debounce(execute, 300);

  function setQuery(q) {
    State.state.searchQuery = q;
    State.state.searchPage = 1;
    debouncedExecute();
  }

  function setLevel(level) {
    State.state.searchLevel = level;
    State.state.searchPage = 1;
    execute();
  }

  function setSource(source) {
    State.state.searchSource = source;
    State.state.searchPage = 1;
    execute();
  }

  function setTimeRange(range) {
    State.state.searchTimeRange = range;
    State.state.searchPage = 1;
    execute();
  }

  function setPage(page) {
    State.state.searchPage = page;
    execute();
  }

  function nextPage() {
    if (State.state.searchResults && State.state.searchPage < State.state.searchResults.pages) {
      setPage(State.state.searchPage + 1);
    }
  }

  function prevPage() {
    if (State.state.searchPage > 1) {
      setPage(State.state.searchPage - 1);
    }
  }

  function clear() {
    State.state.searchQuery = '';
    State.state.searchLevel = '';
    State.state.searchSource = '';
    State.state.searchTimeRange = '1h';
    State.state.searchPage = 1;

    // Reset UI input
    var searchInput = document.getElementById('search-input');
    if (searchInput) searchInput.value = '';
    var searchClear = document.getElementById('search-clear');
    if (searchClear) searchClear.style.display = 'none';
    var timeFilter = document.getElementById('time-filter');
    if (timeFilter) timeFilter.value = '1h';

    // Reset level toggle buttons to "All"
    var levelBtns = document.querySelectorAll('.level-toggle-btn');
    for (var i = 0; i < levelBtns.length; i++) {
      levelBtns[i].classList.toggle('active', levelBtns[i].getAttribute('data-level') === '');
    }

    // Clear any explore filter chip
    var chips = document.getElementById('filter-chips');
    if (chips) chips.innerHTML = '';

    execute();
  }

  function fetchSources() {
    var xhr = new XMLHttpRequest();
    xhr.open('GET', '/api/sources', true);
    xhr.onload = function() {
      if (this.status === 200) {
        try {
          var sources = JSON.parse(this.responseText);
          State.setSources(sources);
        } catch (e) { console.error('Sources parse error:', e); }
      }
    };
    xhr.send();
  }

  return {
    execute: execute,
    setQuery: setQuery,
    setLevel: setLevel,
    setSource: setSource,
    setTimeRange: setTimeRange,
    setPage: setPage,
    nextPage: nextPage,
    prevPage: prevPage,
    clear: clear,
    fetchSources: fetchSources,
  };
})();
