const byId = id => document.getElementById(id);
let state, preview, busy = false;
function element(tag, text, cls) {
  const node = document.createElement(tag);
  node.textContent = text;
  if (cls) node.className = cls;
  return node;
}
function render() {
  const current = state.playing;
  const cards = state.songs.map((song, index) => {
    const role = index === current ? 'Current' : index > current ? 'Next' : 'Played';
    const card = element('article', '', role.toLowerCase());
    card.append(element('div', role, 'role'), element('h2', 'Song ' + (index + 1)),
      element('div', song.bpm + ' BPM', 'tempo'), element('p', 'Pinned chart · ' + song.pinned_chart),
      element('code', song.id));
    return card;
  });
  byId('songs').replaceChildren(...cards);
  const end = current === 1;
  byId('bpm').value = state.songs[1].bpm;
  for (const id of ['bpm','save','preview']) byId(id).disabled = busy || end;
  byId('advance').disabled = busy || end || !preview;
  byId('previewText').textContent = end ? 'End of set' : preview ?
    'Song 2 · ' + preview.bpm + ' BPM · revision ' + preview.revision +
    (preview.revision !== state.revision ? ' (stale)' : '') : '';
  const rows = [];
  const row = (heading, detail) => {
    const div = element('div', '', 'log');
    div.append(element('strong', heading), element('span', detail));
    rows.push(div);
  };
  for (const [id] of state.commands) row('Queued command', id);
  for (const [id, [action, accepted]] of Object.entries(state.receipts)) {
    const description = action.Edit ? 'Tempo ' + action.Edit.bpm + ' BPM' : 'Advance · preview ' + action.Advance.preview;
    row((accepted ? 'Accepted' : 'Rejected') + ' · ' + description, 'Command ' + id);
  }
  for (const event of state.pending) row('Pending delivery', 'Command ' + event.command + ' · Delivery ' + event.id);
  const counts = new Map();
  for (const {event, applied} of state.trace) {
    const n = (counts.get(event.id) || 0) + 1;
    counts.set(event.id, n);
    row('Attempt ' + n + (applied ? ' · Effect committed' : ' · Duplicate skipped'),
      'Command ' + event.command + ' · Delivery ' + event.id);
  }
  byId('trace').replaceChildren(...(rows.length ? rows : [element('p', 'No commands yet.')]));
}
async function refresh() {
  const res = await fetch('/state');
  if (!res.ok) throw Error('Store unavailable. Reload to check persisted state.');
  state = await res.json();
  preview = JSON.parse(sessionStorage.getItem("bandplan.preview." + state.id) || "null");
  render();
}
async function send(action) {
  if (busy) return;
  busy = true;
  render();
  try {
    const key = 'bandplan.pending.' + state.id;
    const old = JSON.parse(sessionStorage.getItem(key) || 'null');
    const payload = old && JSON.stringify(old.action) === JSON.stringify(action) ? old : {id:crypto.randomUUID(), action};
    sessionStorage.setItem(key, JSON.stringify(payload));
    const res = await fetch('/command', {method:'POST', headers:{'Content-Type':'application/json'},
      body: JSON.stringify({id:payload.id, ...action})});
    if (!res.ok && res.status !== 409) throw Error('Save unconfirmed. Reload and check command ' + payload.id);
    sessionStorage.removeItem(key);
    if (action.kind === 'advance') sessionStorage.removeItem('bandplan.preview.' + state.id);
    await refresh();
    byId('status').textContent = res.status === 409 ? (action.kind === 'advance' ? 'Advance rejected. Preview the current revision.' : 'Edit rejected. Check the current song order.') :
      action.kind === 'advance' ? 'Advanced to Song 2.' : 'Next tempo saved.';
  } catch (error) { byId('status').textContent = error.message; }
  finally { busy = false; render(); }
}
byId('edit').onsubmit = event => { event.preventDefault(); if (state) send({kind:'edit', bpm:byId('bpm').valueAsNumber}); };
byId('preview').onclick = () => { preview = {revision:state.revision, bpm:state.songs[1].bpm}; sessionStorage.setItem("bandplan.preview." + state.id, JSON.stringify(preview)); render(); };
byId('advance').onclick = () => { if (preview) send({kind:'advance', preview:preview.revision}); };
refresh().catch(error => { byId('status').textContent = error.message; });
