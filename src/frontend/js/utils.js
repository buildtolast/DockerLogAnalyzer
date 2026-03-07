// === Utility Functions ===
var Utils = (function() {

  // Source colors (consistent palette)
  var SOURCE_COLORS = [
    '#58a6ff', '#3fb950', '#d29922', '#f85149', '#bc8cff',
    '#79c0ff', '#56d364', '#e3b341', '#ff7b72', '#d2a8ff',
    '#39d353', '#db6d28', '#a5d6ff', '#7ee787', '#f0883e',
  ];

  var sourceColorMap = {};

  function sourceColor(source) {
    if (!sourceColorMap[source]) {
      var idx = Object.keys(sourceColorMap).length % SOURCE_COLORS.length;
      sourceColorMap[source] = SOURCE_COLORS[idx];
    }
    return sourceColorMap[source];
  }

  function levelClass(level) {
    if (!level) return 'unknown';
    switch (level.toUpperCase()) {
      case 'ERROR': case 'ERR': return 'error';
      case 'WARN': case 'WARNING': case 'WRN': return 'warn';
      case 'INFO': case 'INF': return 'info';
      case 'DEBUG': case 'DBG': return 'debug';
      case 'TRACE': case 'TRC': return 'trace';
      case 'FATAL': case 'FTL': case 'CRITICAL': return 'fatal';
      default: return 'unknown';
    }
  }

  function formatTimestamp(ts) {
    if (!ts) return '--:--:--';
    var d = new Date(ts);
    if (isNaN(d.getTime())) return ts;
    var h = String(d.getHours()).padStart(2, '0');
    var m = String(d.getMinutes()).padStart(2, '0');
    var s = String(d.getSeconds()).padStart(2, '0');
    return h + ':' + m + ':' + s;
  }

  function formatTimestampFull(ts) {
    if (!ts) return '';
    var d = new Date(ts);
    if (isNaN(d.getTime())) return ts;
    return d.toLocaleString();
  }

  function formatTimestampShort(ts) {
    if (!ts) return '';
    var d = new Date(ts);
    if (isNaN(d.getTime())) return ts;
    var h = String(d.getHours()).padStart(2, '0');
    var m = String(d.getMinutes()).padStart(2, '0');
    var s = String(d.getSeconds()).padStart(2, '0');
    var ms = String(d.getMilliseconds()).padStart(3, '0');
    return h + ':' + m + ':' + s + '.' + ms;
  }

  function formatNumber(n) {
    if (n == null) return '0';
    if (n >= 1000000) return (n / 1000000).toFixed(1) + 'M';
    if (n >= 1000) return (n / 1000).toFixed(1) + 'k';
    return String(n);
  }

  function formatRate(n) {
    if (n == null || n === 0) return '0/s';
    if (n >= 1000) return (n / 1000).toFixed(1) + 'k/s';
    return n.toFixed(1) + '/s';
  }

  function escapeHtml(str) {
    if (!str) return '';
    return str
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function truncate(str, max) {
    if (!str) return '';
    if (str.length <= max) return str;
    return str.substring(0, max) + '...';
  }

  function debounce(fn, delay) {
    var timer;
    return function() {
      var args = arguments;
      var ctx = this;
      clearTimeout(timer);
      timer = setTimeout(function() { fn.apply(ctx, args); }, delay);
    };
  }

  function timeRangeToDate(range) {
    if (!range) return null;
    var now = new Date();
    var match = range.match(/^(\d+)(m|h|d)$/);
    if (!match) return null;
    var n = parseInt(match[1]);
    var unit = match[2];
    if (unit === 'm') return new Date(now.getTime() - n * 60000);
    if (unit === 'h') return new Date(now.getTime() - n * 3600000);
    if (unit === 'd') return new Date(now.getTime() - n * 86400000);
    return null;
  }

  return {
    sourceColor: sourceColor,
    levelClass: levelClass,
    formatTimestamp: formatTimestamp,
    formatTimestampFull: formatTimestampFull,
    formatTimestampShort: formatTimestampShort,
    formatNumber: formatNumber,
    formatRate: formatRate,
    escapeHtml: escapeHtml,
    truncate: truncate,
    debounce: debounce,
    timeRangeToDate: timeRangeToDate,
  };
})();
