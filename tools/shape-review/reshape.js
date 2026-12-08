// Rule-based studies: the reference outline (index 0) reshaped by one rule per
// direction, so every symbol, mark and open stroke gets a candidate.

// Subpaths of `d` as sampled points: [{ points: [[x, y], ...], closed }].
function flatten(d) {
  const tokens = d.match(/[a-zA-Z]|-?(?:\d+\.?\d*|\.\d+)/g) || [];
  const subpaths = [];
  let i = 0, command = '', x = 0, y = 0, sx = 0, sy = 0, cx = 0, cy = 0, current = null;
  const num = () => +tokens[i++];
  const to = (px, py) => { current.points.push([px, py]); x = px; y = py; };
  const curve = (points, steps = 12) => {
    for (let s = 1; s <= steps; s++) {
      const t = s / steps;
      // De Casteljau for quadratic and cubic control polygons.
      let p = points.map(q => q.slice());
      while (p.length > 1) p = p.slice(1).map((q, k) => [p[k][0] + (q[0] - p[k][0]) * t, p[k][1] + (q[1] - p[k][1]) * t]);
      to(p[0][0], p[0][1]);
    }
  };
  while (i < tokens.length) {
    if (/[a-zA-Z]/.test(tokens[i])) command = tokens[i++];
    const rel = command === command.toLowerCase();
    const ox = rel ? x : 0, oy = rel ? y : 0;
    switch (command.toUpperCase()) {
      case 'M': {
        const px = num() + ox, py = num() + oy;
        current = { points: [[px, py]], closed: false };
        subpaths.push(current);
        x = sx = cx = px; y = sy = cy = py;
        command = rel ? 'l' : 'L';
        break;
      }
      case 'L': to(num() + ox, num() + oy); cx = x; cy = y; break;
      case 'H': to(num() + ox, y); cx = x; cy = y; break;
      case 'V': to(x, num() + oy); cx = x; cy = y; break;
      case 'Q': {
        const q = [num() + ox, num() + oy], e = [num() + ox, num() + oy];
        curve([[x, y], q, e]); [cx, cy] = q; break;
      }
      case 'T': {
        const q = [2 * x - cx, 2 * y - cy], e = [num() + ox, num() + oy];
        curve([[x, y], q, e]); [cx, cy] = q; break;
      }
      case 'C': {
        const a = [num() + ox, num() + oy], b = [num() + ox, num() + oy], e = [num() + ox, num() + oy];
        curve([[x, y], a, b, e]); [cx, cy] = b; break;
      }
      case 'S': {
        const a = [2 * x - cx, 2 * y - cy], b = [num() + ox, num() + oy], e = [num() + ox, num() + oy];
        curve([[x, y], a, b, e]); [cx, cy] = b; break;
      }
      case 'A': {
        const rx = num(), ry = num(), phi = num() * Math.PI / 180, large = num(), sweep = num();
        arc(x, y, rx, ry, phi, large, sweep, num() + ox, num() + oy).forEach(p => to(p[0], p[1]));
        cx = x; cy = y; break;
      }
      case 'Z':
        current.closed = true;
        x = cx = sx; y = cy = sy;
        break;
      default: throw new Error('unsupported path command ' + command);
    }
  }
  for (const sub of subpaths) {
    const [first, last] = [sub.points[0], sub.points.at(-1)];
    if (sub.closed && sub.points.length > 1 && Math.hypot(first[0] - last[0], first[1] - last[1]) < 1e-6) sub.points.pop();
  }
  return subpaths;
}

// SVG's endpoint arc parameterization, sampled (SVG 1.1 F.6.5).
function arc(x1, y1, rx, ry, phi, large, sweep, x2, y2) {
  const cos = Math.cos(phi), sin = Math.sin(phi);
  const dx = (x1 - x2) / 2, dy = (y1 - y2) / 2;
  const xp = cos * dx + sin * dy, yp = -sin * dx + cos * dy;
  rx = Math.abs(rx); ry = Math.abs(ry);
  const scale = Math.max(1, Math.sqrt(xp * xp / (rx * rx) + yp * yp / (ry * ry)));
  rx *= scale; ry *= scale;
  const sign = large === sweep ? -1 : 1;
  const k = sign * Math.sqrt(Math.max(0, (rx * rx * ry * ry - rx * rx * yp * yp - ry * ry * xp * xp) / (rx * rx * yp * yp + ry * ry * xp * xp)));
  const cxp = k * rx * yp / ry, cyp = -k * ry * xp / rx;
  const ccx = cos * cxp - sin * cyp + (x1 + x2) / 2, ccy = sin * cxp + cos * cyp + (y1 + y2) / 2;
  const angle = (ux, uy) => Math.atan2(uy, ux);
  const t1 = angle((xp - cxp) / rx, (yp - cyp) / ry);
  let dt = angle((-xp - cxp) / rx, (-yp - cyp) / ry) - t1;
  if (!sweep && dt > 0) dt -= 2 * Math.PI;
  if (sweep && dt < 0) dt += 2 * Math.PI;
  const steps = Math.max(4, Math.ceil(Math.abs(dt) / (Math.PI / 16)));
  const points = [];
  for (let s = 1; s <= steps; s++) {
    const t = t1 + dt * s / steps;
    points.push([ccx + rx * Math.cos(t) * cos - ry * Math.sin(t) * sin, ccy + rx * Math.cos(t) * sin + ry * Math.sin(t) * cos]);
  }
  points[points.length - 1] = [x2, y2];
  return points;
}

const fmt = v => +v.toFixed(2);

// Fillet: every corner sharper than ~12° is rounded with one cut length.
function fillet(d, cut = 11) {
  return flatten(d).map(({ points, closed }) => {
    const n = points.length;
    if (n < 2) return '';
    const corner = k => {
      const p = points[k], a = points[(k - 1 + n) % n], b = points[(k + 1) % n];
      const [ax, ay, bx, by] = [p[0] - a[0], p[1] - a[1], b[0] - p[0], b[1] - p[1]];
      const la = Math.hypot(ax, ay), lb = Math.hypot(bx, by);
      const turn = Math.acos(Math.max(-1, Math.min(1, (ax * bx + ay * by) / (la * lb || 1))));
      if (!la || !lb || turn < .21) return null;
      // Acute tips (bolt, burst) and open strokes keep a tighter round so they stay legible.
      const r = Math.min(cut * (turn > 1.9 ? .35 : 1) * (closed ? 1 : .4), la / 2, lb / 2);
      const pin = [p[0] - ax / la * r, p[1] - ay / la * r], pout = [p[0] + bx / lb * r, p[1] + by / lb * r];
      // Cubic handles at 0.6 of the cut: a continuous, near-circular round.
      const h = .6;
      return { pin, pout, c1: [pin[0] + (p[0] - pin[0]) * h, pin[1] + (p[1] - pin[1]) * h], c2: [pout[0] + (p[0] - pout[0]) * h, pout[1] + (p[1] - pout[1]) * h] };
    };
    const ends = closed ? [] : [0, n - 1];
    const rounds = points.map((_, k) => ends.includes(k) ? null : corner(k));
    const start = rounds[0] ? rounds[0].pout : points[0];
    let out = 'M' + fmt(start[0]) + ' ' + fmt(start[1]);
    for (let k = 1; k <= (closed ? n : n - 1); k++) {
      const j = k % n, r = rounds[j];
      if (r) out += 'L' + fmt(r.pin[0]) + ' ' + fmt(r.pin[1]) + 'C' + [r.c1, r.c2, r.pout].map(p => fmt(p[0]) + ' ' + fmt(p[1])).join(' ');
      else if (k < n || !rounds[0]) out += 'L' + fmt(points[j][0]) + ' ' + fmt(points[j][1]);
    }
    return out + (closed ? 'Z' : '');
  }).join('');
}

// Pixel: closed outlines become the boundary of the grid cells whose centres
// they enclose (even-odd); open strokes snap their vertices to the grid.
function pixel(d, grid = 5) {
  const subpaths = flatten(d);
  const rings = subpaths.filter(s => s.closed && s.points.length > 2).map(s => s.points);
  const snap = v => Math.round(v / grid) * grid;
  let out = subpaths.filter(s => !s.closed).map(({ points }) => {
    const snapped = points.map(p => [snap(p[0]), snap(p[1])]).filter((p, k, all) => !k || p[0] !== all[k - 1][0] || p[1] !== all[k - 1][1]);
    // Steps between snapped vertices: horizontal, then vertical.
    return snapped.length > 1 ? 'M' + snapped[0].join(' ') + snapped.slice(1).map((p, k) => 'H' + p[0] + 'V' + p[1]).join('') : '';
  }).join('');
  if (!rings.length) return out;
  const xs = rings.flat().map(p => p[0]), ys = rings.flat().map(p => p[1]);
  const [i0, i1] = [Math.floor(Math.min(...xs) / grid) - 1, Math.ceil(Math.max(...xs) / grid) + 1];
  const [j0, j1] = [Math.floor(Math.min(...ys) / grid) - 1, Math.ceil(Math.max(...ys) / grid) + 1];
  const inside = (px, py) => {
    let odd = false;
    for (const ring of rings) {
      for (let a = 0, b = ring.length - 1; a < ring.length; b = a++) {
        const [xa, ya] = ring[a], [xb, yb] = ring[b];
        if ((ya > py) !== (yb > py) && px < xa + (py - ya) * (xb - xa) / (yb - ya)) odd = !odd;
      }
    }
    return odd;
  };
  const filled = new Set();
  for (let i = i0; i <= i1; i++) for (let j = j0; j <= j1; j++) if (inside((i + .5) * grid, (j + .5) * grid)) filled.add(i + ',' + j);
  // Directed boundary edges, clockwise around filled cells; holes run the other way.
  const next = new Map();
  const edge = (a, b) => next.set(a.join(','), (next.get(a.join(',')) || []).concat([b]));
  for (const key of filled) {
    const [i, j] = key.split(',').map(Number);
    const empty = (di, dj) => !filled.has((i + di) + ',' + (j + dj));
    if (empty(0, -1)) edge([i, j], [i + 1, j]);
    if (empty(1, 0)) edge([i + 1, j], [i + 1, j + 1]);
    if (empty(0, 1)) edge([i + 1, j + 1], [i, j + 1]);
    if (empty(-1, 0)) edge([i, j + 1], [i, j]);
  }
  for (const [startKey] of next) {
    while (next.get(startKey)?.length) {
      const loop = [startKey.split(',').map(Number)];
      let key = startKey;
      while (true) {
        const options = next.get(key);
        if (!options?.length) break;
        const p = options.pop();
        key = p.join(',');
        if (key === startKey) break;
        loop.push(p);
      }
      // Keep only the corners of the staircase.
      const corners = loop.filter((p, k) => {
        const a = loop[(k - 1 + loop.length) % loop.length], b = loop[(k + 1) % loop.length];
        return (p[0] - a[0]) * (b[1] - p[1]) !== (p[1] - a[1]) * (b[0] - p[0]);
      });
      if (corners.length > 2) out += 'M' + corners.map(p => p[0] * grid + ' ' + p[1] * grid).join('L') + 'Z';
    }
  }
  return out;
}

const reshapers = { fillet, pixel };
const reshaped = new Map();
function reshape(d, rule) {
  if (!d || !reshapers[rule]) return d;
  const key = rule + '|' + d;
  if (!reshaped.has(key)) reshaped.set(key, reshapers[rule](d));
  return reshaped.get(key);
}
if (typeof module !== 'undefined') module.exports = { flatten, fillet, pixel, reshape };
