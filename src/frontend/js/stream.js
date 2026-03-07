// === Live Stream Rendering ===
var Stream = (function() {
  var autoScroll = true;

  function appendEntries(entries) {
    var output = document.getElementById('stream-output');
    if (!output) return;

    var frag = document.createDocumentFragment();

    // Apply search filters to stream entries
    var query = (State.state.searchQuery || '').toLowerCase();
    var levelFilter = State.state.searchLevel || '';
    var sourceFilter = State.state.searchSource || '';

    for (var i = 0; i < entries.length; i++) {
      var entry = entries[i];

      // Apply filters
      if (levelFilter && entry.level !== levelFilter) continue;
      if (sourceFilter && entry.source !== sourceFilter) continue;
      if (query) {
        var msg = ((entry.message || '') + ' ' + (entry.raw_line || '')).toLowerCase();
        if (msg.indexOf(query) < 0) continue;
      }

      var line = document.createElement('div');
      line.className = 'stream-line';

      var lc = Utils.levelClass(entry.level);

      var time = document.createElement('span');
      time.className = 'sl-time';
      time.textContent = Utils.formatTimestampShort(entry.timestamp);

      var level = document.createElement('span');
      level.className = 'sl-level ' + lc;
      level.textContent = (entry.level || 'UNK').substring(0, 5);

      var source = document.createElement('span');
      source.className = 'sl-source';
      source.textContent = entry.source || '';
      source.style.color = Utils.sourceColor(entry.source || '');

      var message = document.createElement('span');
      message.className = 'sl-message';
      message.textContent = entry.message || entry.raw_line || '';

      line.appendChild(time);
      line.appendChild(level);
      line.appendChild(source);
      line.appendChild(message);

      // Click to select
      (function(e) {
        line.addEventListener('click', function() {
          State.selectLog(e);
        });
      })(entry);

      frag.appendChild(line);
    }

    output.appendChild(frag);

    // Trim old lines
    while (output.children.length > State.state.streamMaxLines) {
      output.removeChild(output.firstChild);
    }

    // Auto-scroll
    if (autoScroll && !State.state.streamPaused) {
      var container = document.getElementById('stream-container');
      if (container) {
        container.scrollTop = container.scrollHeight;
      }
    }

    // Update buffer count
    var bufferEl = document.getElementById('stream-buffer');
    if (bufferEl) {
      bufferEl.textContent = output.children.length + ' lines';
    }
  }

  function clear() {
    var output = document.getElementById('stream-output');
    if (output) output.innerHTML = '';
  }

  function setAutoScroll(val) {
    autoScroll = val;
  }

  // Detect manual scroll (disable auto-scroll)
  function initScrollDetection() {
    var container = document.getElementById('stream-container');
    if (!container) return;

    container.addEventListener('scroll', function() {
      var atBottom = container.scrollHeight - container.scrollTop - container.clientHeight < 50;
      autoScroll = atBottom;
    });
  }

  return {
    appendEntries: appendEntries,
    clear: clear,
    setAutoScroll: setAutoScroll,
    initScrollDetection: initScrollDetection,
  };
})();
