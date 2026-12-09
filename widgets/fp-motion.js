(function () {
  "use strict";
  window.fpMotion = {
    enabled: function (cfg) { return cfg.animationEnabled !== false; },
    duration: function (cfg) { return Math.min(1500, Math.max(200, Number(cfg.animationDuration) || 900)); },
    scaled: function (cfg, normal) {
      return this.enabled(cfg) ? Math.max(100, Math.round(normal * this.duration(cfg) / 900)) : 0;
    },
    opacity: function (value, fallback) {
      var darkness = Math.min(100, Math.max(10, Number(value) || fallback));
      return .44 + (darkness - 10) / 90 * .55;
    }
  };
})();
