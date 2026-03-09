// === Utility Functions ===
var Utils = (function() {

  // Source colors — maximally distinct hues for dark backgrounds
  var SOURCE_COLORS = [
    '#3b82f6', // blue
    '#22c55e', // green
    '#ef4444', // red
    '#f59e0b', // amber
    '#a855f7', // purple
    '#06b6d4', // cyan
    '#ec4899', // pink
    '#f97316', // orange
    '#14b8a6', // teal
    '#8b5cf6', // indigo
    '#84cc16', // lime
    '#e11d48', // rose
    '#0ea5e9', // sky
    '#d946ef', // fuchsia
    '#10b981', // emerald
  ];

  var sourceColorMap = {};
  var userColors = JSON.parse(localStorage.getItem('dla_source_colors') || '{}');

  function sourceColor(source) {
    if (userColors[source]) return userColors[source];
    if (!sourceColorMap[source]) {
      var idx = Object.keys(sourceColorMap).length % SOURCE_COLORS.length;
      sourceColorMap[source] = SOURCE_COLORS[idx];
    }
    return sourceColorMap[source];
  }

  function setSourceColor(source, hex) {
    userColors[source] = hex;
    localStorage.setItem('dla_source_colors', JSON.stringify(userColors));
  }

  function resetSourceColor(source) {
    delete userColors[source];
    localStorage.setItem('dla_source_colors', JSON.stringify(userColors));
  }

  function getSourceColors() {
    return SOURCE_COLORS;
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
    setSourceColor: setSourceColor,
    resetSourceColor: resetSourceColor,
    getSourceColors: getSourceColors,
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
