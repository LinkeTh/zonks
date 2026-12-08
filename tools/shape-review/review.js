const $ = id => document.getElementById(id);
const storageKey = 'zonks.shape-review.v0.1.3.1';
const base = 'release/v0.1.3';
const picks = {};
function readPicks() {
  try {
    for (const shape of shapes) {
      const saved = localStorage.getItem(storageKey + '.' + shape.id);
      if (directions.some(direction => direction.id === saved)) picks[shape.id] = saved;
      else delete picks[shape.id];
    }
  } catch {
    // When storage is disabled the in-memory review can still be exported.
  }
}
readPicks();
let active = shapes.find(shape => '#' + shape.id === location.hash) || shapes[0];
let preview = picks[active.id] || directions[0].id;

function svgPath(d, attrs = '') {
  return d ? '<path d="' + d + '" ' + attrs + '/>' : '';
}

function drawing(shape, variant, palette, withLabel = true) {
  const cut = variant === 'cutwork';
  const soft = variant === 'softform';
  const relief = variant === 'relief';
  const inline = variant === 'inline';
  const { rule, effect } = directions.find(direction => direction.id === variant) || {};
  const index = cut ? 1 : soft ? 2 : 0;
  const paths = shape.open || shape.paths || outlines[shape.outline];
  // A rule study of a symbol without a reference outline (text) reshapes the Cutwork marks.
  const d = rule || inline || effect ? reshape(paths[index] || paths[1], rule) : paths[index];
  const { ink, fill, depth, caption, paper } = palette;
  const stroke = shape.open || shape.solid ? caption : ink;
  const marks = reshape(Array.isArray(shape.marks) ? shape.marks[index] : shape.marks, rule);
  const fillColor = shape.open ? 'none' : shape.solid ? caption : fill;
  let transform = (shape.y >= 90 ? 'translate(80 42) scale(.9) translate(-80 -50) ' : '') + (shape.transform || '');
  if (shape.square) transform += ' translate(80 50) scale(.55 .93) translate(-80 -50)';
  if (shape.scale) transform += ' translate(80 50) scale(' + shape.scale + ') translate(-80 -50)';
  if (effect === 'askew') transform += ' translate(80 50) skewX(-9) rotate(-2) translate(-80 -50)';
  const parts = [];
  if (shape.stack) {
    transform += ' translate(0 5) translate(80 50) scale(.9) translate(-80 -50)';
    parts.push(svgPath(d, 'transform="translate(9 -10)"'), svgPath(d, 'transform="translate(5 -5)"'));
  }
  if (relief && d) {
    const shadowFill = shape.open ? 'none' : depth;
    parts.push(svgPath(d, 'transform="translate(5 6)" fill="' + shadowFill + '" stroke="' + depth + '" stroke-width="3.5"'));
  }
  if (effect && d) {
    // Each effect paints behind the face: a hard ink shadow, a heavy lower-right rim, or a long soft shadow.
    const under = {
      comic: 'transform="translate(5 5)" fill="' + (shape.open ? 'none' : ink) + '" stroke="' + ink + '"',
      weighted: 'transform="translate(2.2 2.2)" fill="none" stroke="' + ink + '" stroke-width="4.6"',
      askew: 'transform="translate(7 6)" fill="' + (shape.open ? 'none' : depth) + '" fill-opacity=".3" stroke="' + depth + '" stroke-opacity=".3" stroke-width="3"',
    }[effect];
    parts.push(svgPath(d, under));
  }
  if (inline && d) {
    // A wide ink stroke with a narrower channel in the face colour: two parallel rules.
    const channel = shape.open || shape.solid ? paper : fillColor;
    parts.push(svgPath(d, 'stroke-width="6.6"'), svgPath(d, 'fill="none" stroke="' + channel + '" stroke-width="3"'));
  } else parts.push(svgPath(d));
  if (soft && shape.sweep) parts.push(svgPath(shape.sweep, 'fill="' + depth + '" fill-opacity=".4" stroke-width="1.3"'));
  if (shape.mirror) {
    parts.push(svgPath(d, 'transform="' + flipX + '"'));
    if (relief) parts.push(svgPath(d, 'transform="translate(5 6) ' + flipX + '" stroke="' + depth + '"'));
  }
  if (shape.center || shape.inset) {
    const size = shape.center ? .49 : .79;
    parts.push(svgPath(d, 'transform="translate(80 50) scale(' + size + ') translate(-80 -50)" fill="' + (shape.center ? ink : 'none') + '"'));
  }
  parts.push(svgPath(marks, 'fill="none" stroke-width="' + ({ comic: 3.4, weighted: 1.3 }[effect] || 2.1) + '"'));
  // An unframed label gets a typographic offset in the relief study.
  const text = (color, dx, dy) => '<text x="' + (80 + dx) + '" y="' + ((shape.y || 50) + dy) + '" text-anchor="middle" dominant-baseline="central" fill="' + color + '" font-size="12" font-weight="650">' + shape.sample + '</text>';
  const outside = shape.open || (shape.y || 50) >= 90;
  const label = withLabel && shape.sample ? (relief && shape.id === 'text' ? text(depth, 1.5, 2) : '') + text(outside ? caption : ink, 0, 0) : '';
  return '<g transform="' + transform + '" fill="' + fillColor + '" stroke="' + stroke + '" stroke-width="' + (shape.heavy ? 5 : { comic: 4.4, weighted: 1.3 }[effect] || 2.4) + '" stroke-linejoin="' + (soft || rule === 'fillet' || effect === 'comic' ? 'round' : 'miter') + '" stroke-linecap="round">' + parts.join('') + '</g>' + label;
}

function thumbnail(shape) {
  const icon = shape.id === 'text' ? '<text x="80" y="73" text-anchor="middle" font-size="80" font-family="serif">T</text>' :
    drawing(shape, 'classic', { ink: 'currentColor', fill: 'transparent', depth: 'currentColor', caption: 'currentColor' }, false);
  return '<svg aria-hidden="true" viewBox="0 0 160 100" class="thumb">' + icon + '</svg>';
}

function renderLibrary() {
  const query = $('filter').value.trim().toLowerCase();
  const matches = shapes.filter(shape => [shape.title, shape.group, ...shape.aliases].some(value => value.toLowerCase().includes(query)));
  const nav = $('library');
  nav.replaceChildren();
  let group;
  for (const shape of matches) {
    if (shape.group !== group) {
      group = shape.group;
      const title = document.createElement('h3');
      title.textContent = group;
      nav.append(title);
    }
    const button = document.createElement('button');
    button.type = 'button';
    button.dataset.shape = shape.id;
    if (shape === active) button.setAttribute('aria-current', 'true');
    const chosen = directions.find(item => item.id === picks[shape.id]);
    button.innerHTML = thumbnail(shape) + '<span>' + shape.title + '</span>' +
      (chosen ? '<span class="nav-check" aria-label="Picked ' + chosen.name + '">✓</span>' : '');
    nav.append(button);
  }
  if (!matches.length) nav.innerHTML = '<p class="empty">No matching shapes.</p>';
}

// Find the intersections of the horizontal sample connectors with the painted
// symbol, including transformed, open and layered paths.
function sideContacts(node, center, y) {
  const sceneMatrix = node.ownerSVGElement.getScreenCTM();
  let left = Infinity, right = -Infinity;
  for (const element of node.querySelectorAll('path, text')) {
    const matrix = element.getScreenCTM().inverse().multiply(sceneMatrix);
    const isText = element.tagName === 'text';
    const box = element.getBBox();
    const filled = !isText && getComputedStyle(element).fill !== 'none';
    for (let x = Math.floor(center - 105); x <= center + 105; x++) {
      const p = new DOMPoint(x, y).matrixTransform(matrix);
      const inside = isText ? p.y >= box.y && p.y <= box.y + box.height && p.x >= box.x && p.x <= box.x + box.width :
        (filled && element.isPointInFill(p)) || element.isPointInStroke(p);
      if (inside) { left = Math.min(left, x); right = Math.max(right, x); }
    }
  }
  // Parallel open rails have no ink on the midline.
  if (!Number.isFinite(left) || active.id === 'datastore') {
    const box = node.getBBox();
    const toScene = sceneMatrix.inverse().multiply(node.getScreenCTM());
    left = new DOMPoint(box.x, 50).matrixTransform(toScene).x;
    right = new DOMPoint(box.x + box.width, 50).matrixTransform(toScene).x;
  }
  return [left, right];
}

const compactPreview = matchMedia('(max-width: 35rem)');
function drawPreview() {
  const compact = compactPreview.matches;
  const width = compact ? 360 : 680;
  const center = width / 2;
  const y = 68;
  const scale = compact ? 1 : 1.37;
  const dockY = active.y >= 90 ? y - 8 * scale : y;
  const endWidth = compact ? 53 : 94;
  const leftNode = compact ? 8 : 26;
  const rightNode = width - endWidth - leftNode;
  const palette = { ink: '#2e3424', fill: '#ddf79a', depth: '#869b60', caption: '#ddf79a', paper: '#232533' };
  const endNode = (x, label) => '<g transform="translate(' + x + ' ' + (dockY - 17) + ')"><rect width="' + endWidth + '" height="34" rx="17" fill="#30313f" stroke="#9692ae" stroke-width="1.5"/><text x="' + endWidth / 2 + '" y="17" dominant-baseline="central" text-anchor="middle" fill="#dfdeec" font-size="14">' + label + '</text></g>';
  $('diagram').innerHTML = '<svg aria-label="Example flow with ' + active.title + ' in the center" role="img" viewBox="0 0 ' + width + ' 136"><defs><marker id="arrow" viewBox="0 0 7 8" refX="7" refY="4" markerWidth="7" markerHeight="8" orient="auto" markerUnits="userSpaceOnUse"><path d="M0 0L7 4 0 8Z" fill="#aeabc4"/></marker></defs><g id="wires" fill="none" stroke="#aeabc4" stroke-width="1.5" marker-end="url(#arrow)"></g>' +
    endNode(leftNode, compact ? 'In' : 'Input') + endNode(rightNode, compact ? 'Out' : 'Output') +
    '<g id="subject" transform="translate(' + center + ' ' + y + ') scale(' + scale + ') translate(-80 -50)">' + drawing(active, preview, palette) + '</g></svg>';
  const [left, right] = sideContacts($('subject'), center, dockY);
  $('wires').innerHTML = svgPath('M' + (leftNode + endWidth) + ' ' + dockY + 'H' + (left - 2)) + svgPath('M' + (right + 1) + ' ' + dockY + 'H' + (rightNode - 1));
  $('preview-choice').value = preview;
  $('study-id').textContent = active.id;
}

function renderCards() {
  $('cards').innerHTML = directions.map(direction => {
    const selected = picks[active.id] === direction.id;
    const specimen = drawing(active, direction.id, { ink: '#31323a', fill: direction.fill, depth: '#787269', caption: '#31323a', paper: direction.paper });
    return '<label class="card" style="--paper:' + direction.paper + ';--dot:' + direction.dot + '"><span class="specimen"><svg aria-hidden="true" viewBox="0 0 160 100">' + specimen + '</svg><input aria-label="Pick ' + direction.name + '" type="radio" name="candidate" value="' + direction.id + '"' + (selected ? ' checked' : '') + '></span><span class="card-text"><span class="card-code">Study ' + direction.letter + '</span><strong>' + direction.name + '</strong><span class="card-description">' + direction.caption + '</span></span></label>';
  }).join('');
}
function updatePicks() {
  renderLibrary();
  const count = Object.keys(picks).length;
  $('progress').value = count;
  $('progress-count').textContent = count + ' / ' + shapes.length;
  $('export').disabled = count === 0;
  $('clear').hidden = !picks[active.id];
}
function showShape(id, scrollNav = false) {
  active = shapes.find(shape => shape.id === id) || shapes[0];
  preview = picks[active.id] || directions[0].id;
  const index = shapes.indexOf(active);
  $('previous').disabled = index === 0;
  $('next').disabled = index === shapes.length - 1;
  $('position').textContent = (index + 1) + ' / ' + shapes.length;
  $('title').textContent = active.title;
  $('description').textContent = active.description;
  $('group').textContent = active.group;
  $('save-message').textContent = '';
  renderCards();
  updatePicks();
  drawPreview();
  if (scrollNav) {
    const current = $('library').querySelector('[aria-current]');
    if (current) $('library').scrollTop += current.getBoundingClientRect().top - $('library').getBoundingClientRect().top - 35;
  }
}
function navigate(id, scrollNav) {
  history.replaceState(null, '', '#' + id);
  showShape(id, scrollNav);
}
function savePick(direction) {
  if (direction) {
    picks[active.id] = direction;
    preview = direction;
  } else {
    delete picks[active.id];
  }
  let message = direction ? active.title + ' · ' + directions.find(item => item.id === direction).name + ' selected.' : active.title + ' pick cleared.';
  try {
    if (direction) localStorage.setItem(storageKey + '.' + active.id, direction);
    else localStorage.removeItem(storageKey + '.' + active.id);
  } catch {
    message += ' Browser storage is unavailable. Export your picks to keep them.';
  }
  updatePicks();
  drawPreview();
  $('save-message').textContent = message;
}
$('filter').addEventListener('input', renderLibrary);
$('library').addEventListener('click', event => {
  const button = event.target.closest('button[data-shape]');
  if (button) {
    navigate(button.dataset.shape, false);
    $('study').focus({ preventScroll: true });
  }
});
$('previous').onclick = () => navigate(shapes[shapes.indexOf(active) - 1].id, true);
$('next').onclick = () => navigate(shapes[shapes.indexOf(active) + 1].id, true);
$('cards').addEventListener('change', event => savePick(event.target.value));
$('clear').onclick = () => {
  savePick(null);
  renderCards();
  $('cards').querySelector('input').focus({ preventScroll: true });
};
$('preview-choice').onchange = event => {
  preview = event.target.value;
  drawPreview();
};
$('export').onclick = () => {
  const selections = shapes.filter(shape => picks[shape.id]).map(shape => ({
    shape: shape.id, name: shape.title, candidate: picks[shape.id],
  }));
  const json = JSON.stringify({ base, catalogVersion: 1, totalShapes: shapes.length, selections }, null, 2) + '\n';
  const url = URL.createObjectURL(new Blob([json], { type: 'application/json' }));
  const link = document.createElement('a');
  link.href = url;
  link.download = 'zonks-flow-shape-picks.json';
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
};
window.addEventListener('storage', event => {
  if (event.key !== null && !event.key.startsWith(storageKey + '.')) return;
  const previous = picks[active.id];
  readPicks();
  if (picks[active.id] !== previous) {
    preview = picks[active.id] || directions[0].id;
    for (const radio of $('cards').querySelectorAll('input')) radio.checked = radio.value === picks[active.id];
    drawPreview();
  }
  updatePicks();
});
compactPreview.addEventListener('change', drawPreview);
document.querySelector('.skip').onclick = event => {
  event.preventDefault();
  $('study').focus();
};
window.addEventListener('hashchange', () => {
  const shape = shapes.find(item => '#' + item.id === location.hash);
  if (shape) showShape(shape.id, true);
});
$('preview-choice').innerHTML = directions.map(item => '<option value="' + item.id + '">' + item.name + '</option>').join('') + '<option value="classic">Reference sketch</option>';
$('total').textContent = shapes.length;
$('progress').max = shapes.length;
showShape(active.id, true);
document.fonts.ready.then(drawPreview);
