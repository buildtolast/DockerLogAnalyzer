// === Initialization ===
(function() {
  document.addEventListener('DOMContentLoaded', function() {
    // Initialize modules
    App.init();
    Panel.initResize();
    Stream.initScrollDetection();
    Insights.init();
    Perf.init();

    // View toggle buttons
    var viewBtns = document.querySelectorAll('.view-btn');
    for (var i = 0; i < viewBtns.length; i++) {
      viewBtns[i].addEventListener('click', function() {
        State.setView(this.getAttribute('data-view'));
      });
    }

    // Search input
    var searchInput = document.getElementById('search-input');
    if (searchInput) {
      searchInput.addEventListener('input', function() {
        var clearBtn = document.getElementById('search-clear');
        if (clearBtn) clearBtn.style.display = this.value ? '' : 'none';
        Search.setQuery(this.value);
      });

      searchInput.addEventListener('keydown', function(e) {
        if (e.key === 'Enter') {
          Search.execute();
        }
      });
    }

    // Search clear button
    var searchClear = document.getElementById('search-clear');
    if (searchClear) {
      searchClear.addEventListener('click', function() {
        var input = document.getElementById('search-input');
        if (input) input.value = '';
        this.style.display = 'none';
        Search.clear();
      });
    }

    // Level toggle buttons
    var levelBtns = document.querySelectorAll('.level-toggle-btn');
    for (var li = 0; li < levelBtns.length; li++) {
      levelBtns[li].addEventListener('click', function() {
        // Update active state
        var allBtns = document.querySelectorAll('.level-toggle-btn');
        for (var b = 0; b < allBtns.length; b++) {
          allBtns[b].classList.toggle('active', allBtns[b] === this);
        }
        Search.setLevel(this.getAttribute('data-level'));
      });
    }

    // Time filter
    var timeFilter = document.getElementById('time-filter');
    if (timeFilter) {
      timeFilter.addEventListener('change', function() {
        Search.setTimeRange(this.value);
      });
    }

    // Pagination
    var prevBtn = document.getElementById('page-prev');
    if (prevBtn) {
      prevBtn.addEventListener('click', function() { Search.prevPage(); });
    }

    var nextBtn = document.getElementById('page-next');
    if (nextBtn) {
      nextBtn.addEventListener('click', function() { Search.nextPage(); });
    }

    // Panel close
    var panelClose = document.getElementById('panel-close');
    if (panelClose) {
      panelClose.addEventListener('click', function() { Panel.close(); });
    }

    // Stream toggle (pause/resume)
    var streamToggle = document.getElementById('stream-toggle');
    if (streamToggle) {
      streamToggle.addEventListener('click', function() {
        State.setStreamPaused(!State.state.streamPaused);
      });
    }

    // Set initial view
    State.setView(State.state.currentView);

    // Fetch initial data
    Search.fetchSources();

    // Start WebSocket
    WS.connect();

    // Fetch app config for dynamic title
    App.fetchAppConfig();

    // Initial search (loads recent logs)
    Search.execute();

    console.log('Docker Log Analyzer initialized');
  });
})();
