'use strict';
/* Shared theme helpers (bar + process manager): derives a small, coherent
   palette from a user-picked accent colour. The semantic temperature/alert
   colours are intentionally left alone. */
(function () {
  function hexToHsl(hex) {
    const m = /^#?([0-9a-f]{6})$/i.exec(String(hex || '').trim());
    if (!m) return [210, 0.8, 0.55];
    const n = parseInt(m[1], 16);
    const r = ((n >> 16) & 255) / 255;
    const g = ((n >> 8) & 255) / 255;
    const b = (n & 255) / 255;
    const max = Math.max(r, g, b), min = Math.min(r, g, b);
    const l = (max + min) / 2;
    const d = max - min;
    const s = d === 0 ? 0 : d / (1 - Math.abs(2 * l - 1));
    let h = 0;
    if (d !== 0) {
      if (max === r) h = ((g - b) / d) % 6;
      else if (max === g) h = (b - r) / d + 2;
      else h = (r - g) / d + 4;
      h *= 60;
      if (h < 0) h += 360;
    }
    return [h, s, l];
  }

  function hslToHex(h, s, l) {
    h = ((h % 360) + 360) % 360;
    s = Math.min(1, Math.max(0, s));
    l = Math.min(1, Math.max(0, l));
    const c = (1 - Math.abs(2 * l - 1)) * s;
    const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
    const m = l - c / 2;
    let r = 0, g = 0, b = 0;
    if (h < 60) { r = c; g = x; }
    else if (h < 120) { r = x; g = c; }
    else if (h < 180) { g = c; b = x; }
    else if (h < 240) { g = x; b = c; }
    else if (h < 300) { r = x; b = c; }
    else { r = c; b = x; }
    const hx = v => Math.round((v + m) * 255).toString(16).padStart(2, '0');
    return '#' + hx(r) + hx(g) + hx(b);
  }

  function luminance(hex) {
    const m = /^#?([0-9a-f]{6})$/i.exec(hex || '');
    if (!m) return 0.5;
    const n = parseInt(m[1], 16);
    const c = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map(v => {
      v /= 255;
      return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
    });
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
  }

  function palette(hex) {
    const [h, s0, l0] = hexToHsl(hex);
    const s = Math.min(0.9, Math.max(0.55, s0 || 0.75));
    const l = Math.min(0.68, Math.max(0.45, l0 || 0.55));
    const base = '#' + /^#?([0-9a-f]{6})$/i.exec(hex)[1];
    return {
      cpu: base,
      mem: hslToHex(h + 38, s, l),
      gpu: hslToHex(h + 132, s, l),
      on: luminance(base) > 0.26 ? '#0b0d12' : '#ffffff',
    };
  }

  /** Apply (or clear) the custom accent variables on <html>. */
  window.applyMonitorAccent = function (s) {
    const root = document.documentElement;
    const hex = s && s.customAccent;
    if (hex && /^#[0-9a-f]{6}$/i.test(hex)) {
      const p = palette(hex);
      root.style.setProperty('--c-cpu', p.cpu);
      root.style.setProperty('--c-mem', p.mem);
      root.style.setProperty('--c-gpu', p.gpu);
      root.style.setProperty('--on-accent', p.on);
    } else {
      ['--c-cpu', '--c-mem', '--c-gpu', '--on-accent'].forEach(v => root.style.removeProperty(v));
    }
  };
})();
