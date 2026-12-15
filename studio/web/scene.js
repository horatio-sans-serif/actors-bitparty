// Orthographic, orbitable scene. The model and inspector exchange stable IDs only.
export function el(tag, text, cls) {
  const item = document.createElement(tag);
  if (text != null) item.textContent = text;
  if (cls) item.className = cls;
  return item;
}
export function button(name, fn, cls) {
  const b = el('button', name, cls);
  b.type = 'button';
  b.onclick = fn;
  return b;
}
export function scene(surface, model, selected, pick, enter, key, list) {
  surface.replaceChildren();
  surface.className = list ? 'list' : 'scene';
  const handler = model.layout === 'handler';
  if (handler) surface.classList.add('rail');
  const media = matchMedia('(max-width:780px)');
  const cards = new Map(),
    points = new Map();
  const saveKey = 'goatwand.view/1/' + key;
  let view = JSON.parse(localStorage.getItem(saveKey) || 'null') || {
    x: 0,
    y: 0,
    yaw: 0.12,
    pitch: 0.14,
    scale: 1,
    offsets: {},
  };
  const save = () => localStorage.setItem(saveKey, JSON.stringify(view));
  const canvas = el('canvas');
  if (!list) surface.append(canvas);
  const ctx = canvas.getContext('2d');
  let drag = null,
    suppress = false;
  for (const node of model.nodes) {
    const b = button(
      '',
      () => {
        if (!suppress) pick(node.id);
      },
      list ? '' : 'node',
    );
    b.dataset.node = node.id;
    b.ondblclick = () => enter(node.id);
    b.append(el('small', node.label), el('b', node.name), el('strong', node.detail));
    b.onkeydown = (e) => {
      if (e.key === 'Enter' && e.shiftKey) {
        e.preventDefault();
        enter(node.id);
      }
    };
    if (node.reached) b.classList.add('reached');
    if (node.failed) b.classList.add('failed');
    if (node.pinned) b.classList.add('pinned');
    cards.set(node.id, b);
    surface.append(b);
  }
  function mark(id) {
    for (const [k, b] of cards) {
      b.classList.toggle('selected', k === id);
      b.setAttribute('aria-pressed', k === id);
    }
  }
  mark(selected);
  let unit = 1;
  function repaint() {
    if (list) return;
    const w = surface.clientWidth,
      h = surface.clientHeight,
      dpr = devicePixelRatio || 1;
    if (!w || !h) return;
    canvas.width = w * dpr;
    canvas.height = h * dpr;
    ctx.scale(dpr, dpr);
    const compact = media.matches;
    const tree = model.layout === 'tree';
    const n = model.nodes.length;
    const depth = Math.max(1, ...model.nodes.map(node => (node.column ?? 0) + 1));
    const lanes = Math.max(1, ...model.nodes.map(node => Math.abs(node.lane ?? 0) * 2 + 1));
    const vertical = handler && (compact || (w < 740 && h > w));
    const cols = handler ? (vertical ? lanes : depth) : tree ? 2 : Math.max(1, Math.min(n, compact ? 2 : Math.floor(w / 218) || 1));
    const rows = handler ? (vertical ? depth : lanes) : tree ? Math.max(1, n - 1) : Math.ceil(n / cols);
    const dx = handler ? (vertical ? 174 : 164) : compact ? 166 : 251,
      dy = handler ? (vertical ? 116 : 178) : compact ? 103 : 139;
    const bw = (cols - 1) * dx + (compact ? 152 : 211),
      bh = (rows - 1) * dy + (compact ? 92 : 122);
    const fit = Math.min(1, (w - 18) / bw, (h - 26) / bh);
    unit = view.scale * Math.max(handler ? 0.16 : 0.62, fit);
    const cy = Math.cos(view.yaw),
      sy = Math.sin(view.yaw),
      cx = Math.cos(view.pitch),
      sx = Math.sin(view.pitch);
    const project = (a, b, z) => {
      const x = a * cy + z * sy,
        depth = z * cy - a * sy;
      return {
        x: w / 2 + view.x + x * unit,
        y: h / 2 + view.y + (b * cx - depth * sx) * unit,
        z: depth * cx + b * sx,
      };
    };
    ctx.fillStyle = '#9caea091';
    const gap = 24 * unit;
    for (let x = (w / 2 + view.x) % gap; x < w; x += gap)
      for (let y = (h / 2 + view.y) % gap; y < h; y += gap) ctx.fillRect(x, y, 1.4, 1.4);
    model.nodes.forEach((node, i) => {
      const k = handler ? (vertical ? node.lane + (cols - 1) / 2 : node.column) : tree ? (i === 0 ? 0 : 1) : i % cols;
      const count = handler ? rows : tree ? rows : Math.ceil(n / cols);
      const row = handler ? (vertical ? node.column : node.lane + (rows - 1) / 2) : tree ? (i === 0 ? (count - 1) / 2 : i - 1) : Math.floor(i / cols);
      const [ox, oy] = view.offsets[node.id] || [0, 0];
      const p = project(
        (k - (cols - 1) / 2) * dx + ox,
        (row - (count - 1) / 2) * dy + oy,
        tree && i === 0 ? 50 : 0,
      );
      points.set(node.id, p);
      const b = cards.get(node.id);
      b.style.left = p.x + 'px';
      b.style.top = p.y + 'px';
      b.style.zIndex = String(Math.max(1, Math.round(p.z + 500)));
      b.style.transform = 'translate(-50%,-50%) scale(' + unit + ')';
    });
    for (const [from, to, live, output, input] of model.edges) {
      const a = points.get(from),
        b = points.get(to);
      if (!a || !b) continue;
      if (handler) {
        // Two pins between a comparison and branch need distinct tracks.
        const bend = output === 'Condition' ? 23 : output === 'Yes' || input === 'Yes' ? -15 :
          output === 'No' || input === 'No' ? 15 : -9;
        const offset = bend * unit;
        const [x1, y1, x2, y2] = vertical ? [a.x + offset, a.y, b.x + offset, b.y] :
          [a.x, a.y + offset, b.x, b.y + offset];
        const x = (x1 + x2) / 2, y = (y1 + y2) / 2;
        ctx.save();
        ctx.strokeStyle = live ? '#a7650d' : '#688475';
        ctx.lineWidth = live ? 3 : 1.7;
        if (output === 'Condition') ctx.setLineDash([4, 3]);
        ctx.beginPath();
        ctx.moveTo(x1, y1);
        if (vertical) ctx.bezierCurveTo(x1, y, x2, y, x2, y2);
        else ctx.bezierCurveTo(x, y1, x, y2, x2, y2);
        ctx.stroke();
        const text = ['Yes','No'].includes(output) ? output :
          ['Yes','No'].includes(input) ? input : output === 'Condition' ? 'T/F' : vertical ? '↓' : '→';
        ctx.font = 'bold ' + 14 * unit + 'px system-ui';
        const width = ctx.measureText(text).width + 6 * unit;
        ctx.fillStyle = live ? '#fff0cc' : '#edf0e8';
        ctx.fillRect(x - width/2, y - 9*unit, width, 18*unit);
        ctx.fillStyle = live ? '#784406' : '#365749';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(text,x,y);
        ctx.restore();
        continue;
      }
      const mx = (a.x + b.x) / 2;
      ctx.strokeStyle = live ? '#ae690f' : '#648475';
      ctx.lineWidth = live ? 3 : 1.8;
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.bezierCurveTo(mx, a.y, mx, b.y, b.x, b.y);
      ctx.stroke();
      const x = mx,
        y = (a.y + b.y) / 2;
      ctx.fillStyle = ctx.strokeStyle;
      ctx.beginPath();
      ctx.arc(x, y, live ? 5 : 3, 0, Math.PI * 2);
      ctx.fill();
    }
  }
  const observer = new ResizeObserver(repaint);
  if (!list) observer.observe(surface);
  surface.onpointerdown = (e) => {
    if (list || e.button !== 0) return;
    const b = e.target.closest('button');
    drag = {
      x: e.clientX,
      y: e.clientY,
      mode: b ? 'node' : e.shiftKey ? 'pan' : 'orbit',
      id: b?.dataset.node,
      origin: b || surface,
    };
    suppress = false;
  };
  surface.onpointermove = (e) => {
    if (!drag || list) return;
    const x = e.clientX - drag.x,
      y = e.clientY - drag.y;
    if (!suppress && Math.hypot(x, y) < 4) return;
    if (!suppress) drag.origin.setPointerCapture(e.pointerId);
    suppress = true;
    drag.x = e.clientX;
    drag.y = e.clientY;
    if (drag.mode === 'node') {
      const p = (view.offsets[drag.id] ??= [0, 0]);
      p[0] += x / unit;
      p[1] += y / unit;
    } else if (drag.mode === 'pan') {
      view.x += x;
      view.y += y;
    } else {
      view.yaw += x / 165;
      view.pitch = Math.max(-1.2, Math.min(1.2, view.pitch + y / 185));
    }
    repaint();
  };
  surface.onpointercancel = surface.onpointerup = () => {
    if (drag && suppress) save();
    drag = null;
    setTimeout(() => (suppress = false), 0);
  };
  surface.onwheel = (e) => {
    if (list) return;
    e.preventDefault();
    view.scale = Math.max(0.35, Math.min(2, view.scale * Math.exp(-e.deltaY / 500)));
    repaint();
    save();
  };
  repaint();
  return {
    mark,
    fit() {
      view = { x: 0, y: 0, yaw: 0.12, pitch: 0.14, scale: 1, offsets: {} };
      save();
      repaint();
    },
    dispose() {
      observer.disconnect();
      surface.onpointerdown =
        surface.onpointerup =
        surface.onpointermove =
        surface.onpointercancel =
        surface.onwheel =
          null;
    },
  };
}
