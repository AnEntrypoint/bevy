(function () {
  var log = [];
  function pulse(strength, ms) {
    var request = { strength: strength, ms: ms };
    log.push(request);
    window.__haptics = log;
    if (navigator.vibrate && strength > 0) {
      navigator.vibrate(ms);
    }
    return request;
  }
  window.PlatformHaptics = { pulse: pulse, log: log };
})();
