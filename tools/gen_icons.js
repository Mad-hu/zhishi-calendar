// 把 index.html 里的 SVG 图标转换成 Rust 可直接绘制的几何数据（build-time 工具）。
// 用法：node gen_icons.js <输出 icons.rs 路径>
const fs = require('fs');

// ---------------- SVG 路径解析 ----------------
function tokenizePath(d) {
  const re = /([MmLlHhVvCcSsQqTtAaZz])|(-?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?)/g;
  const out = [];
  let m;
  while ((m = re.exec(d))) {
    if (m[1]) out.push(m[1]);
    else out.push(parseFloat(m[2]));
  }
  return out;
}

// SVG 椭圆弧端点参数化 -> 中心参数化 -> 三次贝塞尔
function arcToCubics(x1, y1, rx, ry, phiDeg, fa, fs, x2, y2) {
  if (rx === 0 || ry === 0) return [[x2, y2, x2, y2, x2, y2]];
  const phi = (phiDeg * Math.PI) / 180;
  const cosP = Math.cos(phi), sinP = Math.sin(phi);
  const dx = (x1 - x2) / 2, dy = (y1 - y2) / 2;
  const x1p = cosP * dx + sinP * dy;
  const y1p = -sinP * dx + cosP * dy;
  rx = Math.abs(rx); ry = Math.abs(ry);
  const lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
  if (lam > 1) { rx *= Math.sqrt(lam); ry *= Math.sqrt(lam); }
  let sign = fa === fs ? -1 : 1;
  let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
  let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
  let co = sign * Math.sqrt(Math.max(0, num / den));
  const cxp = co * (rx * y1p) / ry;
  const cyp = co * (-ry * x1p) / rx;
  const cx = cosP * cxp - sinP * cyp + (x1 + x2) / 2;
  const cy = sinP * cxp + cosP * cyp + (y1 + y2) / 2;
  const ang = (ux, uy, vx, vy) => {
    const dot = ux * vx + uy * vy;
    const len = Math.hypot(ux, uy) * Math.hypot(vx, vy);
    let a = Math.acos(Math.max(-1, Math.min(1, dot / len)));
    if (ux * vy - uy * vx < 0) a = -a;
    return a;
  };
  let th1 = ang(1, 0, (x1p - cxp) / rx, (y1p - cyp) / ry);
  let dth = ang((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry);
  if (!fs && dth > 0) dth -= 2 * Math.PI;
  if (fs && dth < 0) dth += 2 * Math.PI;
  const n = Math.ceil(Math.abs(dth) / (Math.PI / 2));
  const delta = dth / n;
  const t = (4 / 3) * Math.tan(delta / 4);
  const pt = (th) => {
    const c = Math.cos(th), s = Math.sin(th);
    return [cx + rx * c * cosP - ry * s * sinP, cy + rx * c * sinP + ry * s * cosP];
  };
  const dpt = (th) => {
    const c = Math.cos(th), s = Math.sin(th);
    return [-rx * s * cosP - ry * c * sinP, -rx * s * sinP + ry * c * cosP];
  };
  const segs = [];
  for (let i = 0; i < n; i++) {
    const a0 = th1 + i * delta, a1 = a0 + delta;
    const p0 = pt(a0), p1 = pt(a1);
    const d0 = dpt(a0), d1 = dpt(a1);
    segs.push([p0[0] + t * d0[0], p0[1] + t * d0[1], p1[0] - t * d1[0], p1[1] - t * d1[1], p1[0], p1[1]]);
  }
  return segs;
}

function pathToCmds(d) {
  const tk = tokenizePath(d);
  const cmds = [];
  let i = 0, cx = 0, cy = 0, sx = 0, sy = 0;
  let prevCmd = '', prevC2 = [0, 0], prevQ = [0, 0];
  const num = () => { const v = tk[i++]; if (typeof v !== 'number') throw new Error('bad path near ' + i + ': ' + d.slice(0, 60)); return v; };
  let cmd = '';
  while (i < tk.length) {
    if (typeof tk[i] === 'string') cmd = tk[i++];
    const rel = cmd === cmd.toLowerCase();
    const C = cmd.toUpperCase();
    const ox = rel ? cx : 0, oy = rel ? cy : 0;
    if (C === 'M') {
      cx = num() + ox; cy = num() + oy; sx = cx; sy = cy;
      cmds.push({ op: 0, v: [cx, cy, 0, 0, 0, 0] });
      cmd = rel ? 'l' : 'L';
      prevCmd = 'M';
    } else if (C === 'L') {
      cx = num() + ox; cy = num() + oy;
      cmds.push({ op: 1, v: [cx, cy, 0, 0, 0, 0] });
      prevCmd = 'L';
    } else if (C === 'H') {
      cx = num() + (rel ? cx : 0);
      cmds.push({ op: 1, v: [cx, cy, 0, 0, 0, 0] });
      prevCmd = 'H';
    } else if (C === 'V') {
      cy = num() + (rel ? cy : 0);
      cmds.push({ op: 1, v: [cx, cy, 0, 0, 0, 0] });
      prevCmd = 'V';
    } else if (C === 'C') {
      const x1 = num() + ox, y1 = num() + oy, x2 = num() + ox, y2 = num() + oy, x = num() + ox, y = num() + oy;
      cmds.push({ op: 2, v: [x1, y1, x2, y2, x, y] });
      prevC2 = [x2, y2]; prevCmd = 'C'; cx = x; cy = y;
    } else if (C === 'S') {
      let x1 = cx, y1 = cy;
      if (prevCmd === 'C' || prevCmd === 'S') { x1 = 2 * cx - prevC2[0]; y1 = 2 * cy - prevC2[1]; }
      const x2 = num() + ox, y2 = num() + oy, x = num() + ox, y = num() + oy;
      cmds.push({ op: 2, v: [x1, y1, x2, y2, x, y] });
      prevC2 = [x2, y2]; prevCmd = 'S'; cx = x; cy = y;
    } else if (C === 'Q') {
      const qx = num() + ox, qy = num() + oy, x = num() + ox, y = num() + oy;
      cmds.push({ op: 2, v: [cx + (2 / 3) * (qx - cx), cy + (2 / 3) * (qy - cy), x + (2 / 3) * (qx - x), y + (2 / 3) * (qy - y), x, y] });
      prevQ = [qx, qy]; prevCmd = 'Q'; cx = x; cy = y;
    } else if (C === 'T') {
      let qx = cx, qy = cy;
      if (prevCmd === 'Q' || prevCmd === 'T') { qx = 2 * cx - prevQ[0]; qy = 2 * cy - prevQ[1]; }
      const x = num() + ox, y = num() + oy;
      cmds.push({ op: 2, v: [cx + (2 / 3) * (qx - cx), cy + (2 / 3) * (qy - cy), x + (2 / 3) * (qx - x), y + (2 / 3) * (qy - y), x, y] });
      prevQ = [qx, qy]; prevCmd = 'T'; cx = x; cy = y;
    } else if (C === 'A') {
      const rx = num(), ry = num(), phi = num(), fa = num(), fs = num();
      const x = num() + ox, y = num() + oy;
      for (const s of arcToCubics(cx, cy, rx, ry, phi, fa, fs, x, y)) {
        cmds.push({ op: 2, v: s });
      }
      cx = x; cy = y; prevCmd = 'A';
    } else if (C === 'Z') {
      cmds.push({ op: 3, v: [0, 0, 0, 0, 0, 0] });
      cx = sx; cy = sy; prevCmd = 'Z';
    } else throw new Error('unknown cmd ' + cmd);
  }
  return cmds;
}

const K = 0.5522847498307936;
function circlePath(cx, cy, r) {
  const k = K * r;
  return [
    { op: 0, v: [cx + r, cy, 0, 0, 0, 0] },
    { op: 2, v: [cx + r, cy + k, cx + k, cy + r, cx, cy + r] },
    { op: 2, v: [cx - k, cy + r, cx - r, cy + k, cx - r, cy] },
    { op: 2, v: [cx - r, cy - k, cx - k, cy - r, cx, cy - r] },
    { op: 2, v: [cx + k, cy - r, cx + r, cy - k, cx + r, cy] },
    { op: 3, v: [0, 0, 0, 0, 0, 0] },
  ];
}
function rectPath(x, y, w, h, rx) {
  if (!rx) {
    return [
      { op: 0, v: [x, y, 0, 0, 0, 0] },
      { op: 1, v: [x + w, y, 0, 0, 0, 0] },
      { op: 1, v: [x + w, y + h, 0, 0, 0, 0] },
      { op: 1, v: [x, y + h, 0, 0, 0, 0] },
      { op: 3, v: [0, 0, 0, 0, 0, 0] },
    ];
  }
  const r = Math.min(rx, w / 2, h / 2), k = K * r;
  return [
    { op: 0, v: [x + r, y, 0, 0, 0, 0] },
    { op: 1, v: [x + w - r, y, 0, 0, 0, 0] },
    { op: 2, v: [x + w - r + k, y, x + w, y + r - k, x + w, y + r] },
    { op: 1, v: [x + w, y + h - r, 0, 0, 0, 0] },
    { op: 2, v: [x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h] },
    { op: 1, v: [x + r, y + h, 0, 0, 0, 0] },
    { op: 2, v: [x + r - k, y + h, x, y + h - r + k, x, y + h - r] },
    { op: 1, v: [x, y + r, 0, 0, 0, 0] },
    { op: 2, v: [x, y + r - k, x + r - k, y, x + r, y] },
    { op: 3, v: [0, 0, 0, 0, 0, 0] },
  ];
}

// ---------------- SVG 片段解析 ----------------
function parseColor(v) {
  if (v === undefined || v === null || v === 'none') return null;
  if (v === 'currentColor') return 0;
  let m = /^#([0-9a-fA-F]{6})$/.exec(v);
  if (m) return 0xff000000 + parseInt(m[1], 16);
  m = /^rgba?\(([^)]+)\)$/.exec(v);
  if (m) {
    const p = m[1].split(',').map(s => s.trim());
    const a = p[3] !== undefined ? Math.round(parseFloat(p[3]) * 255) : 255;
    return (a << 24 >>> 0) + (parseInt(p[0]) << 16) + (parseInt(p[1]) << 8) + parseInt(p[2]);
  }
  throw new Error('unsupported color ' + v);
}
function parseAttrs(text) {
  const o = {};
  const re = /([a-zA-Z:-]+)="([^"]*)"/g;
  let m;
  while ((m = re.exec(text))) o[m[1]] = m[2];
  return o;
}
function translateOf(t) {
  if (!t) return [0, 0];
  const m = /translate\(([^)]+)\)/.exec(t);
  if (!m) throw new Error('unsupported transform ' + t);
  const p = m[1].split(/[ ,]+/).filter(Boolean).map(Number);
  return [p[0] || 0, p[1] || 0];
}
function parseSvg(svg) {
  const vb = /viewBox="0 0 ([\d.]+) ([\d.]+)"/.exec(svg);
  const root = parseAttrs(svg.slice(0, svg.indexOf('>') + 1));
  const shapes = [];
  const stack = [{}];
  const body = svg.slice(svg.indexOf('>') + 1);
  const re = /<(\/?)(g|path|circle|rect|polyline|line)\b([^>]*?)(\/?)>/g;
  let m;
  while ((m = re.exec(body))) {
    const [, closing, tag, attrText, selfClose] = m;
    if (tag === 'g') {
      if (closing) { stack.pop(); continue; }
      const a = parseAttrs(attrText);
      const parent = stack[stack.length - 1];
      const st = Object.assign({}, parent, a);
      // 仅支持 translate 叠加
      const pt = parent._tx || [0, 0];
      const tt = translateOf(a.transform);
      st._tx = [pt[0] + tt[0], pt[1] + tt[1]];
      if (!selfClose) stack.push(st);
      continue;
    }
    const a = Object.assign({}, stack[stack.length - 1], parseAttrs(attrText));
    if (a.transform) { const tt = translateOf(a.transform); a._tx = [(a._tx ? a._tx[0] : 0) + tt[0], (a._tx ? a._tx[1] : 0) + tt[1]]; }
    const tx = a._tx || [0, 0];
    let cmds;
    if (tag === 'path') cmds = pathToCmds(a.d);
    else if (tag === 'circle') cmds = circlePath(parseFloat(a.cx), parseFloat(a.cy), parseFloat(a.r));
    else if (tag === 'rect') cmds = rectPath(parseFloat(a.x), parseFloat(a.y), parseFloat(a.width), parseFloat(a.height), parseFloat(a.rx || 0));
    else if (tag === 'polyline') {
      const pts = a.points.trim().split(/[ ,]+/).map(Number);
      cmds = [{ op: 0, v: [pts[0], pts[1], 0, 0, 0, 0] }];
      for (let i = 2; i < pts.length; i += 2) cmds.push({ op: 1, v: [pts[i], pts[i + 1], 0, 0, 0, 0] });
    } else if (tag === 'line') {
      cmds = [{ op: 0, v: [parseFloat(a.x1), parseFloat(a.y1), 0, 0, 0, 0] }, { op: 1, v: [parseFloat(a.x2), parseFloat(a.y2), 0, 0, 0, 0] }];
    }
    if (tx[0] || tx[1]) {
      cmds = cmds.map(c => {
        const v = c.v.slice();
        if (c.op === 0 || c.op === 1) { v[0] += tx[0]; v[1] += tx[1]; }
        else if (c.op === 2) { v[0] += tx[0]; v[1] += tx[1]; v[2] += tx[0]; v[3] += tx[1]; v[4] += tx[0]; v[5] += tx[1]; }
        return { op: c.op, v };
      });
    }
    shapes.push({
      fill: parseColor(a.fill !== undefined ? a.fill : root.fill),
      stroke: parseColor(a.stroke !== undefined ? a.stroke : root.stroke),
      width: parseFloat(a['stroke-width'] !== undefined ? a['stroke-width'] : (root['stroke-width'] || 1)),
      roundCap: (a['stroke-linecap'] || root['stroke-linecap']) === 'round',
      roundJoin: (a['stroke-linejoin'] || root['stroke-linejoin']) === 'round',
      opacity: parseFloat(a.opacity !== undefined ? a.opacity : 1),
      cmds,
    });
  }
  return { vb: parseFloat(vb[1]), shapes };
}

// ---------------- 图标源（与 index.html 保持一致） ----------------
function cloudShape(fill, y) {
  return '<g fill="' + fill + '" transform="translate(0 ' + y + ')">' +
    '<circle cx="17" cy="28" r="7"/><circle cx="27" cy="23" r="9.5"/><circle cx="36" cy="28.5" r="6.5"/>' +
    '<rect x="15" y="27" width="23" height="9.5" rx="4.75"/></g>';
}
const W = 'viewBox="0 0 48 48"';
const wIcon = {
  sunny: `<svg ${W}><circle cx="24" cy="24" r="8.5" fill="#f7b23b"/><g stroke="#f7b23b" stroke-width="3" stroke-linecap="round" fill="none"><path d="M24 6.5v4.5M24 37v4.5M6.5 24H11M37 24h4.5M11.6 11.6l3.2 3.2M33.2 33.2l3.2 3.2M36.4 11.6l-3.2 3.2M14.8 33.2l-3.2 3.2"/></g></svg>`,
  partly: `<svg ${W}><circle cx="30" cy="17" r="6.5" fill="#f7b23b"/><g stroke="#f7b23b" stroke-width="2.6" stroke-linecap="round" fill="none"><path d="M30 5v3M30 26v3M18 17h3M39 17h3M21.5 8.5l2.1 2.1M36.4 23.4l2.1 2.1M38.5 8.5l-2.1 2.1"/></g>${cloudShape('#b6c2d1', 2)}</svg>`,
  cloudy: `<svg ${W}>${cloudShape('#c6cfda', -3)}${cloudShape('#a9b6c7', 3)}</svg>`,
  fog: `<svg ${W}>${cloudShape('#a9b6c7', -4)}<g stroke="#9aa8b8" stroke-width="2.6" stroke-linecap="round"><path d="M14 38h20M18 43h14"/></g></svg>`,
  rain: `<svg ${W}>${cloudShape('#a3b1c3', -3)}<g stroke="#3f96e8" stroke-width="2.8" stroke-linecap="round"><path d="M18 38l-1.5 4M26 38l-1.5 4M34 38l-1.5 4"/></g></svg>`,
  snow: `<svg ${W}>${cloudShape('#a9b6c7', -3)}<g fill="#69b7f0"><circle cx="18" cy="39.5" r="2"/><circle cx="26" cy="42" r="2"/><circle cx="34" cy="39.5" r="2"/></g></svg>`,
  thunder: `<svg ${W}>${cloudShape('#95a4b6', -3)}<path d="M27 30l-6 9.5h4.8l-2 7 7.6-9.8h-4.8l2.4-6.7z" fill="#f7b23b"/></svg>`,
  night: `<svg ${W}><path d="M30.5 9.5A14.5 14.5 0 1 0 39 33.5 12 12 0 0 1 30.5 9.5z" fill="#f4c55a"/><circle cx="14" cy="13" r="1.4" fill="#f4c55a"/><circle cx="37" cy="9" r="1.1" fill="#f4c55a"/><circle cx="41" cy="19" r="1" fill="#f4c55a"/></svg>`,
  none: `<svg ${W}>${cloudShape('#cfd6df', 0)}</svg>`,
};
const F = 'viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"';
const icons = {
  gear: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3.2"/><path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1.03 1.56V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1.11-1.56 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.7 1.7 0 0 0 .34-1.87 1.7 1.7 0 0 0-1.56-1.03H3a2 2 0 1 1 0-4h.09a1.7 1.7 0 0 0 1.56-1.11 1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.7 1.7 0 0 0 1.87.34h.09a1.7 1.7 0 0 0 1.03-1.56V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1.03 1.56 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.7 1.7 0 0 0-.34 1.87v.09a1.7 1.7 0 0 0 1.56 1.03H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.56 1.03z"/></svg>`,
  pen: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 20h4L19.5 8.5a2.12 2.12 0 0 0-3-3L5 17v3z"/><path d="M14.5 6.5l3 3"/></svg>`,
  close: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M3.5 3.5l9 9M12.5 3.5l-9 9"/></svg>`,
  close17: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M3.5 3.5l9 9M12.5 3.5l-9 9"/></svg>`,
  chev_down: `<svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 4.5L6 8l3.5-3.5"/></svg>`,
  chev_left: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M10 3.5L5.5 8l4.5 4.5"/></svg>`,
  chev_right: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 3.5L10.5 8 6 12.5"/></svg>`,
  locate: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 21s7-5.6 7-11.5A7 7 0 0 0 5 9.5C5 15.4 12 21 12 21z"/><circle cx="12" cy="9.5" r="2.6"/></svg>`,
  refresh: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 11a8 8 0 1 0-2.3 5.7"/><path d="M20 5v6h-6"/></svg>`,
  fact_temp: `<svg ${F}><path d="M14 14.8V5a2 2 0 1 0-4 0v9.8a4 4 0 1 0 4 0z"/></svg>`,
  fact_wind: `<svg ${F}><path d="M3 8h11a3 3 0 1 0-3-3"/><path d="M3 12h16a3 3 0 1 1-3 3"/><path d="M3 16h7"/></svg>`,
  fact_humi: `<svg ${F}><path d="M12 3s6 6.6 6 11a6 6 0 0 1-12 0c0-4.4 6-11 6-11z"/></svg>`,
  fact_rain: `<svg ${F}><path d="M6 14a4 4 0 0 1 .6-8 5.5 5.5 0 0 1 10.5 1.4A3.4 3.4 0 0 1 17 14"/><path d="M9 17l-1 3M13 17l-1 3M17 17l-1 3"/></svg>`,
  fact_feel: `<svg ${F}><circle cx="12" cy="12" r="4"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6l1.4 1.4M17 17l1.4 1.4M18.4 5.6L17 7M7 17l-1.4 1.4"/></svg>`,
  fact_sun: `<svg ${F}><path d="M5 18h14"/><path d="M8 18a4 4 0 0 1 8 0"/><path d="M12 7V4M6.3 9.6L8 11M17.7 9.6L16 11"/></svg>`,
  check: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>`,
  bell: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 2h-15z"/><path d="M10 20.5a2.2 2.2 0 0 0 4 0"/></svg>`,
  heart: `<svg viewBox="0 0 24 24" fill="currentColor" stroke="none"><path d="M12 20.6S4.2 15.8 4.2 10.2A4.7 4.7 0 0 1 12 7a4.7 4.7 0 0 1 7.8 3.2c0 5.6-7.8 10.4-7.8 10.4z"/></svg>`,
  note: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4.5" y="4.5" width="15" height="15" rx="3"/><path d="M8.5 9.5h7M8.5 13h7M8.5 16.5h4.5"/></svg>`,
  todo_list: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="5.2" cy="6.5" r="1.4" fill="currentColor" stroke="none"/><circle cx="5.2" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="5.2" cy="17.5" r="1.4" fill="currentColor" stroke="none"/><path d="M9.4 6.5h9.4M9.4 12h9.4M9.4 17.5h6.8"/></svg>`,
  memo: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M13.5 3.8H6.8c-1.1 0-2 .9-2 2v12.4c0 1.1.9 2 2 2h10.4c1.1 0 2-.9 2-2V9.5z"/><path d="M13.5 3.8v5.7h5.7"/><path d="M8.8 13h6.4M8.8 16.2h4.2"/></svg>`,
  plus: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>`,
  trash: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h16M9 7V5h6v2M6.5 7l1 12.5h9L17.5 7M10 11v5M14 11v5"/></svg>`,
  clock: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8.2"/><path d="M12 7.5V12l3 2"/></svg>`,
};
for (const k of Object.keys(wIcon)) icons['wx_' + k] = wIcon[k];

// ---------------- 输出 Rust ----------------
const fmt = (n) => {
  const s = (Math.round(n * 1000) / 1000).toString();
  return s.includes('.') || s.includes('e') ? s : s + '.0';
};
const opt = (c) => (c === null ? 'None' : `Some(${c === 0 ? 0 : c}u32)`);
let out = `// 由 tools/gen_icons.js 从 index.html 的 SVG 图标自动生成，请勿手改。\n
#[derive(Clone, Copy)]
pub struct Cmd {
    /// 0 = Move, 1 = Line, 2 = Cubic, 3 = Close
    pub op: u8,
    pub v: [f32; 6],
}

#[derive(Clone, Copy)]
pub struct Shape {
    /// None = 不填充；Some(0) = currentColor；其余为 0xAARRGGBB
    pub fill: Option<u32>,
    pub stroke: Option<u32>,
    pub width: f32,
    pub round_cap: bool,
    pub round_join: bool,
    pub opacity: f32,
    pub cmds: &'static [Cmd],
}

#[derive(Clone, Copy)]
pub struct Icon {
    pub vb: f32,
    pub shapes: &'static [Shape],
}

`;
for (const name of Object.keys(icons)) {
  const { vb, shapes } = parseSvg(icons[name]);
  out += `pub static ${name.toUpperCase()}: Icon = Icon {\n    vb: ${fmt(vb)},\n    shapes: &[\n`;
  for (const sh of shapes) {
    out += `        Shape { fill: ${opt(sh.fill)}, stroke: ${opt(sh.stroke)}, width: ${fmt(sh.width)}, round_cap: ${sh.roundCap}, round_join: ${sh.roundJoin}, opacity: ${fmt(sh.opacity)}, cmds: &[\n`;
    for (const c of sh.cmds) {
      out += `            Cmd { op: ${c.op}, v: [${c.v.map(fmt).join(', ')}] },\n`;
    }
    out += `        ] },\n`;
  }
  out += `    ],\n};\n\n`;
}
fs.writeFileSync(process.argv[2], out);
console.log('icons written:', Object.keys(icons).length, 'bytes', out.length);
