import { scene, el, button } from './scene.js';
const $ = (id) => document.getElementById(id);
const surface = $('surface'),
  inspector = $('inspect'),
  review = $('review'),
  track = $('track');
const row = (...nodes) => {
  const r = el('div', null, 'row');
  r.append(...nodes);
  return r;
};
function field(name, input) {
  const label = el('label', name);
  label.append(input);
  return label;
}
function input(id, value, type = 'text') {
  const x = el('input');
  x.id = id;
  x.type = type;
  x.value = value;
  return x;
}
function select(id, entries, initial) {
  const s = el('select');
  s.id = id;
  for (const [value, title] of entries) {
    const n = el('option', title);
    n.value = value;
    s.append(n);
  }
  if (initial != null) s.value = initial;
  return s;
}
function stat(k, v) {
  return row(el('span', k, 'quiet'), el('strong', v));
}
function action(name, fn, style, disabled = false) {
  const b = button(name, () => run(fn), style);
  b.disabled = disabled;
  return b;
}
function say(msg, err = false) {
  $('status').textContent = msg;
  $('status').classList.toggle('error', err);
}
const gigNote = name => ['EditGigAnnotation', 'UndoGigAnnotation'].includes(name);
const privateNote = name => gigNote(name) || ['EditAnnotation', 'EditSetAnnotation'].includes(name);
const tabs = ['Structure', 'Handler', 'Trace', 'Tests', 'Gig', 'Rehearsal'];
let gig, directory, inputs, sections, handler;
let editingSections = false;
let inputView = false;
let scope = 'brunch',
  tab = 'Structure',
  child = '',
  selected = '',
  snapshot,
  liveScene,
  model,
  list = false;
let target = '',
  busy = false,
  offline = false,
  bundle,
  incoming,
  candidateError,
  preview = null,
  rootName,
  activeCommand,
  lastTest,
  trial;
const store = (k, v) => localStorage.setItem('studio/1/' + k, JSON.stringify(v));
const load = (k) => JSON.parse(localStorage.getItem('studio/1/' + k) || 'null');
const forget = (k) => localStorage.removeItem('studio/1/' + k);
const pendingKey = () => scope + '/' + target + '/pending';
const testKey = () => scope + '/' + target + '/test';
const titles = {
  LastItem: 'Keep at least one item or remove its parent.',
  MissingAnnotation: 'That annotation no longer exists. Refresh Studio.',
  UseSections: 'Edit words under Song sections.',
  TrialUnavailable: 'The native test could not run. Your input plan is saved.',
  RoleInUse: 'Change or clear the assigned input before removing this role.',
  NoInputProfile: 'Publish the simulated show first.',
  UnboundLine: 'Assign both inputs and check again.',
  UnknownVenue: 'Choose a venue in this workspace.',
  NoSchedule: 'Set the venue and schedule first.',
  BadDuration: 'Enter a positive duration in whole minutes.',
  BadInstant: 'Enter a valid date and time in whole minutes.',
  VenueZone: 'The venue time zone changed. Refresh the schedule.',
  EndBeforeStart: 'End must follow start.',
  NoHistory: 'The draft has changed. Refresh to check the last edit.',
  PoisonedInput: 'The saved command was damaged.',
  Expired: 'The ten-minute limit passed. Review the change again.',
  ClockInvalid: 'The clock moved back. Check the time before trying again.',
  OperationConflict: 'This ID already belongs to a different change.',
  HandlerFault: 'The handler stopped before commit.',
  PolicyFault: 'The permission check failed.',
  BadSchema: 'Check the value and try again.',
  VersionConflict: 'Revision changed. Preview again.',
  ShowLocked: 'End the rehearsal to change the loaded set.',
  PermissionDenied: 'Permission denied.',
  NoRoute: 'No route to this actor.',
  StaleEpoch: 'The controller changed.',
  PortMismatch: 'These ports cannot connect.',
  ChordOffset: 'Move the chord to a character that will remain in the word first.',
  UnchangedChord: 'Change the chord or its character before reviewing.',
  UseChordEditor: 'Refresh the chart and choose a chord position.',
  MissingAnchor: 'Reattach each missing chord or Studio annotation first.',
  WaitCycle: 'That wire creates a cycle.',
  PortOccupied: 'This port already has a wire.',
  NotPublished: 'Publish a handler first.',
  MissingInput: 'Add one Input first.',
  MissingReturn: 'Add one Return first.',
  JoinOrder: 'Connect the Yes path to Yes and the No path to No on the same Join.',
  GuardMismatch: 'The number and condition must come from the same path.',
  OpenBranch: 'Connect both paths to a Join before returning.',
  BadField: 'Choose a field starting with a lowercase letter. Use up to 24 letters, digits or underscores. Avoid constructor and prototype.',
  StateFull: 'This actor has 32 fields. Choose an existing field.',
  WriteConflict: 'Two steps can save to the same field in one run. Choose a different field.',
  OutOfRange: 'Validate needs a value between 0 and 100.',
  Overflow: 'The number is too large for this step.',
  UnconnectedPort: 'Connect the open port first.',
  UnreachableNode: 'Connect all the nodes.',
  BundleMismatch: 'The show does not match this preview.',
  QueueFull: 'Queue full. Check Trace before trying again.',
};
async function run(fn) {
  if (busy) return;
  busy = true;
  try {
    await fn();
  } catch (e) {
    say(e.message, true);
  } finally {
    busy = false;
    $('retry').hidden = !load(pendingKey());
  }
}
async function api(url, body) {
  const response = await fetch(url, {
    method: body ? 'POST' : 'GET',
    headers: { 'X-Studio': '1', ...(body ? { 'Content-Type': 'application/json' } : {}) },
    body: body ? JSON.stringify(body) : undefined,
  });
  const data = await response.json();
  if (!response.ok) {
    const code = data?.error || 'Unavailable';
    const error = Error(titles[code] || code);
    error.code = code;
    error.status = response.status;
    error.data = data;
    throw error;
  }
  return data;
}
const endpoint = () => '/v1/workspaces/' + scope;
const send = (body) => api(endpoint() + '/commands', { target, ...body });
const read = () => api(endpoint() + '/actors/' + target);
const hex = (bytes) =>
  [...new Uint8Array(bytes)].map((b) => b.toString(16).padStart(2, '0')).join('');
const encode = (s) => new TextEncoder().encode(s);
async function authenticated(record) {
  const trusted = load('publicKey');
  if (!trusted || !record || JSON.stringify(record.publicKey) !== JSON.stringify(trusted))
    throw Error('Unknown signing key.');
  const key = await crypto.subtle.importKey('raw', new Uint8Array(trusted), 'Ed25519', false, [
    'verify',
  ]);
  if (
    !(await crypto.subtle.verify(
      'Ed25519',
      key,
      new Uint8Array(record.signature),
      encode(record.body),
    )) ||
    hex(await crypto.subtle.digest('SHA-256', encode(record.body))) !== record.manifest
  )
    throw Error('Invalid show signature.');
  return JSON.parse(record.body);
}
async function verify(record) {
  const body = await authenticated(record);
  if (['bandplan.show/4','bandplan.show/5'].includes(body.schema)) sections ??= await import('./sections.js');
  else if (!sections) {
    try { sections = await import('./sections.js'); } catch { /* Older flat-chart shell. */ }
  }
  if (body.scope !== 'brunch' || !validScenes(body)) throw Error('Invalid show format.');
  const pins = new Map();
  for (const { song, chart, pin } of body.rows) {
    if ((pins.has(song) && pins.get(song) !== pin) || await inputHash(chart) !== pin)
      throw Error('The chart does not match the signed set.');
    pins.set(song, pin);
  }
  return { ...body, manifest: record.manifest };
}
async function pin(state) {
  const key = await api('/v1/key');
  if (!load('publicKey')) store('publicKey', key);
  const signed = await api('/v1/gigs/brunch/bundle');
  const checked = await verify(signed);
  if (checked.manifest !== state.published.manifest)
    throw Error('Show changed. Refresh the preview.');
  bundle = checked;
  store('bundle', signed);
  incoming = null;
  candidateError = false;
  if (!state.candidate) return forget('candidate');
  try {
    const record = await api('/v1/gigs/brunch/candidate');
    const next = await verify(record);
    checkPair(bundle, next);
    if (next.manifest !== state.candidate.manifest) throw Error('Revision changed.');
    store('candidate', { base: bundle.manifest, record });
    incoming = next;
  } catch {
    candidateError = true;
    forget('candidate');
  }
}
async function refresh() {
  let result;
  try {
    result = await read();
    handler = null;
    if (tab === 'Handler' && result.handlerVersion === 2) {
      const editor = await import('./handler.js');
      handler = editor.create(result, { action, field, input, select, row, stat, inspector, send,
        envelope, propose, say, inputHash, redraw(id) { if (id) selected = id; render(); } });
    }
    if (result.songSections) sections ??= await import('./sections.js');
    if (target === 'gig' && !gig) gig = await import('./gig.js');
    if (inputView && !result.catalog?.inputs) inputView = false;
    if (inputView && !inputs) inputs = await import('./inputs.js');
    if (inputView && !load('publicKey')) store('publicKey', await api('/v1/key'));
    if (target === 'gig' && result.catalog && !directory) directory = await import('./directory.js');
  } catch (err) {
    if (err.code === 'PermissionDenied' && target === 'gig') {
      await go('Structure');
      return say('This gig needs an owner session.', true);
    }
    if (err.code === 'NoRoute' && target === 'gig') {
      await go('Structure');
      return say('The running Studio has no gig schedule yet.', true);
    }
    if (err.code || scope !== 'brunch' || !load('bundle')) throw err;
    offline = true;
    tab = 'Rehearsal';
    target = 'set';
    try {
      bundle = await verify(load('bundle'));
    } catch (error) {
      bundle = null;
      liveScene?.dispose();
      surface.replaceChildren();
      inspector.replaceChildren();
      track.replaceChildren();
      $('view').replaceChildren(action('Reconnect', refresh));
      $('mode').textContent = 'Unverified';
      throw error;
    }
    const saved = load('controller');
    incoming = null;
    candidateError = false;
    try {
      const pending = load('candidate');
      if (pending?.base === bundle.manifest && saved?.incoming) {
        const checked = await verify(pending.record);
        checkPair(bundle, checked);
        if (checked.manifest !== saved.incoming) throw Error('Wrong proposal.');
        incoming = checked;
      } else if (saved?.incoming) candidateError = true;
    } catch { candidateError = true; }
    let active = null;
    if (saved?.slot && load('activeShow')) {
      const old = await verify(load('activeShow'));
      const row = old.rows.find((r) => r.id === saved.slot);
      if (row && old.manifest === saved.manifest)
        active = { slot: row, revision: old.revision, manifest: old.manifest, mix: old.mix };
    }
    snapshot = {
      revision: saved?.revision ?? bundle.revision,
      epoch: bundle.epoch,
      graph: 1,
      state: { rows: bundle.rows, show_seq: saved?.sequence || 0, active, lock: saved?.lock },
      trace: [],
      pending: 0,
    };
    render();
    say('Offline. Verified signed show. Reconnect to commit a cue.');
    return;
  }
  snapshot = result;
  offline = false;
  if (scope === 'brunch' && target === 'set') {
    if (snapshot.state.published) {
      await pin(snapshot.state);
      const active = snapshot.state.active;
      if (active?.manifest === bundle.manifest) store('activeShow', load('bundle'));
      store('controller', {
        incoming: snapshot.state.candidate?.manifest,
        lock: snapshot.state.lock,
        sequence: snapshot.state.show_seq,
        slot: active?.slot.id,
        manifest: active?.manifest,
        revision: snapshot.revision,
      });
    } else bundle = null;
  }
  lastTest = load(testKey());
  render();
}
function go(next, root = scope, sub = '', focus = '') {
  editingSections = false;
  scope = root;
  tab = next;
  if (scope === 'home' && ['Rehearsal', 'Gig'].includes(tab)) tab = 'Structure';
  const logicTrace = tab === 'Trace' && sub === 'logic';
  const gigTrace = tab === 'Trace' && scope === 'brunch' && sub === 'gig';
  child = tab === 'Structure' && scope === 'brunch' ? sub : '';
  inputView = tab === 'Gig' && sub === 'inputs';
  selected = focus || (inputView ? 'desk' : tab === 'Gig' ? 'schedule' : '');
  target = tab === 'Gig' || gigTrace ? 'gig' : tab === 'Handler' || logicTrace ? 'logic' : scope === 'brunch' ? 'set' : 'room';
  rootName = scope === 'brunch' ? 'Brunch' : 'Studio thermostat';
  $('scope').value = scope;
  document.title = rootName + ' / ' + tab + ' | GOATWAND';
  history.replaceState(
    null,
    '',
    '#' + [scope, tab, logicTrace ? 'logic' : gigTrace ? 'gig' : inputView ? 'inputs' : child].filter(Boolean).map(encodeURIComponent).join('/'),
  );
  say('Drag to orbit. Shift-drag to pan. Double-click to enter.');
  return refresh();
}
function envelope(action, payload) {
  return {
    operation_id: crypto.randomUUID(),
    scope_id: scope,
    target_actor_id: target,
    exchange_id: scope + '.exchange',
    graph_revision: snapshot.graph,
    expected_revision: snapshot.revision,
    authority_epoch: snapshot.epoch,
    schema_version: 1,
    action,
    payload,
  };
}
function detail(c) {
  const p = c.payload;
  switch (c.action) {
    case 'UndoDraft':
      return 'The published show and current cue stay unchanged.';
    case 'SaveNotes':
      return (p.role === 'guitar' ? 'Guitar' : 'Singer') + ' · ' +
        (p.layer === 'show' ? 'Show default' : 'Occurrence ' + (snapshot.state.rows.findIndex((r) => r.id === p.slot) + 1));
    case 'SaveScene': {
      const index = snapshot.state.rows.findIndex((item) => item.id === p.slot);
      const where =
        p.layer === 'show'
          ? 'Show default'
          : 'Occurrence ' + (index + 1) + ' · ' + snapshot.state.rows[index].chart.title;
      const change =
        p.value === null
          ? 'inherit ' + (p.field === 'mute' ? 'mute' : 'gain')
          : p.field === 'mute'
            ? p.value
              ? 'mute'
              : 'unmute'
            : (p.value / 10).toFixed(1) + ' dB';
      return (
        where +
        ' · ' +
        lines.get(p.line) +
        ' · ' +
        change +
        (p.layer === 'show' ? '. Occurrence overrides stay in place.' : '. Only this copy changes.')
      );
    }
    case 'SetReverb':
      return 'Guitar reverb to ' + p.wet + '% on this occurrence only. Vocal stays at 8%.';
    case 'Duplicate':
      return 'Create an independent copy directly after this song.' +
        (snapshot.state.studioAnnotations?.some(a => a.target.kind === 'slot' && a.target.id === p.slot)
          ? ' Copy its Studio notes. Cues stay on the original.' : '');
    case 'Move':
      return 'Move the occurrence with its current settings.';
    case 'Publish':
      if (p.basedOn) return 'Publish for review. The loaded show and current cue stay in place.';
      return (
        'Pin all ' +
        snapshot.state.rows.length +
        ' occurrences and charts. Assign simulated input A to Guitar and B to Vocal.'
      );
    case 'Cue':
      return 'Cue the selected occurrence from signed show r' + p.preview + '.';
    case 'Rebase':
      return 'Load this revision in maintenance. The current cue will clear. Choose the next song manually.';
    case 'SetArmed':
      return p.armed ? 'Lock this set for silent rehearsal.' : 'Clear the current cue and return to maintenance.';
    case 'Remove':
      return 'Remove this occurrence from the draft.';
    case 'AddActor':
      return 'Add ' + p.kind + ' to this draft handler.';
    case 'Connect':
      return 'Connect the selected output to the chosen input.';
    default:
      return (
        Object.values(p)
          .filter((x) => x != null)
          .map((x) => (String(x).length > 28 ? String(x).slice(0, 8) : x))
          .join(' / ') || 'Apply to the current draft.'
      );
  }
}
const songLabels = {
  title: 'Title', originalArtist: 'Original artist', key: 'Key', bpm: 'Chart BPM', year: 'Year',
  copyright: 'Copyright', provenance: 'Source', notes: 'Studio notes',
};
function songDiff(current, next, song) {
  const a = current.charts[song], b = next.charts[song];
  const group = el('section', null, 'song-changes');
  if (sections && a.key !== b.key) group.append(sections.summaryLine(b));
  group.append(stat('Chart', 'r' + a.revision + ' → r' + b.revision));
  for (const [k, label] of Object.entries(songLabels)) {
    const left = k === 'notes' ? current.studioNotes?.[song] : a[k];
    const right = k === 'notes' ? next.studioNotes?.[song] : b[k];
    if (left !== right) group.append(stat(label, (left ?? '—') + ' → ' + (right ?? '—')));
  }
  next.rows.forEach((r, i) => {
    if (r.song !== song) return;
    const source = next.slots[i].tempo == null ? 'Chart' : 'Override';
    group.append(stat('Slot ' + (i + 1) + ' · ' + source, r.bpm + ' BPM · ' + r.guitar + '% guitar'));
  });
  group.append(el('small', 'The loaded show and cue stay unchanged. Studio notes stay off stage.'));
  return group;
}
function undoPreview(current, proposed, original) {
  const info = $('diff');
  $('change').textContent = 'Undo draft edit';
  info.prepend(stat('Last edit', original.action.replace(/([a-z])([A-Z])/g, '$1 $2')));
  const changed = (name, old, next) => {
    if (old !== next) info.append(stat(name, old + ' → ' + next));
  };
  function mixer(a, b) {
    for (const [id, title] of lines) {
      const gain = (v) =>
        v?.[id]?.gainTenthsDb == null ? 'Inherit' : v[id].gainTenthsDb / 10 + ' dB';
      const mute = (v) => (v?.[id]?.mute == null ? 'Inherit' : v[id].mute ? 'On' : 'Off');
      changed(title + ' gain', gain(a), gain(b));
      changed(title + ' mute', mute(a), mute(b));
    }
  }
  if (JSON.stringify(current.mix) !== JSON.stringify(proposed.mix)) {
    info.append(el('strong', 'Show defaults'));
    mixer(current.mix, proposed.mix);
  }
  const values = (state) =>
    new Map(state.rows.map((r, i) => [r.id, { ...r, pos: i + 1, slot: state.slots[i] }]));
  const from = values(current),
    to = values(proposed);
  for (const id of new Set([...from.keys(), ...to.keys()])) {
    const a = from.get(id),
      b = to.get(id);
    if (!a || !b) {
      info.append(
        stat((b ? 'Restore' : 'Remove') + ' position ' + (b || a).pos, (b || a).chart.title),
        el('code', id),
      );
    } else if (
      !['Remove', 'Add', 'Duplicate'].includes(original.action) &&
      (a.pos !== b.pos || JSON.stringify(a.slot) !== JSON.stringify(b.slot))
    ) {
      info.append(el('strong', a.pos + ' · ' + a.chart.title), el('code', id));
      changed('Position', a.pos, b.pos);
      changed('Guitar reverb', a.guitar + '%', b.guitar + '%');
      changed('Source', a.guitarSource, b.guitarSource);
      changed('Tempo', a.bpm + ' BPM', b.bpm + ' BPM');
      changed(
        'Tempo source',
        a.slot.tempo == null ? 'Chart' : 'Occurrence',
        b.slot.tempo == null ? 'Chart' : 'Occurrence',
      );
      mixer(a.slot.mix, b.slot.mix);
    }
  }
  for (const [song, chart] of Object.entries(proposed.charts)) {
    const old = current.charts[song];
    if (old.revision === chart.revision) continue;
    if (['EditSection','EditChord'].includes(original.action) || (original.action === 'AttachChord' && chart.arrangement)) {
      info.append(sections.comparison(old, chart, proposed.orphans.filter(o => o.song === song)));
      continue;
    }
    if (original.action === 'EditMetadata') {
      info.append(songDiff(current, proposed, song));
      continue;
    }
    info.append(el('strong', chart.title));
    changed('Chart revision', old.revision, chart.revision);
    const phrase = (c) =>
      c.words.map((w) => (c.chords[w.id] ? '[' + c.chords[w.id] + '] ' : '') + w.text).join(' ');
    info.append(
      el('small', 'Current words and chords'),
      el('p', phrase(old)),
      el('small', 'After undo'),
      el('p', phrase(chart)),
    );
  }
}
async function propose(action, payload = {}, suggestion = false) {
  if (load(pendingKey())) throw Error('Reconcile the previous command first.');
  const cmd = envelope(action, payload);
  await reviewCommand(cmd, suggestion);
}
async function reviewCommand(cmd, suggestion = false, retry = null) {
  const prediction = await send({ op: 'test', command: cmd });
  if (prediction.status !== 'tested') throw Error('Preview unavailable.');
  if (suggestion) {
    const input = await inputHash(cmd);
    const state = await inputHash(prediction.state);
    const expected = cmd.payload.degrees;
    if (cmd.scope_id !== 'home' || cmd.target_actor_id !== 'room' || cmd.action !== 'SetTarget' ||
        expected !== suggestion.target - 1 || prediction.basedOn !== cmd.expected_revision ||
        prediction.input !== input || prediction.digest !== state || prediction.effects !== 0 ||
        prediction.state.room !== suggestion.room || prediction.state.target !== expected ||
        prediction.state.heat !== (suggestion.room < expected) ||
        JSON.stringify(prediction.steps) !== JSON.stringify(['outbox','edge.inbox','edge.outbox','target.inbox','would commit']))
      throw Error('The test result does not match the proposal. Nothing sent.');
    requireSuggestion(suggestion);
    say('Test passed. No live changes.');
  }
  if (
    retry &&
    (prediction.input !== retry.input || (retry.expected && prediction.digest !== retry.expected))
  )
    throw Error('The saved preview no longer matches. Nothing sent.');
  trial = { cmd, prediction, suggestion };
  $('change').textContent = cmd.action.replace(/([a-z])([A-Z])/g, '$1 $2');
  $('diff').replaceChildren(
    el('p', detail(cmd)),
    stat('Based on', 'r' + prediction.basedOn),
    stat('Test path', '3 hops'),
    stat('Live changes', 'None'),
  );
  if (target === 'logic' && handler) {
    await handler.verify(cmd, prediction);
    handler.preview(cmd, prediction.state, $('diff'));
  }
  const songEdit = cmd.action === 'UndoDraft' ? snapshot.undo?.action : cmd.action;
  if (['EditMetadata', 'EditSection', 'EditAnnotation', 'EditSetAnnotation', 'EditChord'].includes(songEdit) ||
      (cmd.action === 'AttachChord' && snapshot.state.charts[cmd.payload.song]?.arrangement)) {
    const next = prediction.state;
    if (prediction.effects !== 0 || prediction.basedOn !== cmd.expected_revision ||
        prediction.input !== await inputHash(cmd) || prediction.digest !== await inputHash(next) ||
        ['published', 'candidate', 'active', 'slots', 'show_seq', 'lock'].some(
          (k) => JSON.stringify(next[k]) !== JSON.stringify(snapshot.state[k])))
      throw Error('The song preview changed. Refresh before editing.');
    if (['EditSection','AttachChord','EditChord'].includes(cmd.action)) {
      const { song } = cmd.payload;
      $('change').textContent = cmd.action === 'EditChord' ? 'Review chord' : 'Review arrangement';
      $('diff').replaceChildren(sections.comparison(snapshot.state.charts[song], next.charts[song],
        next.orphans.filter(o => o.song === song)));
    }
    if (cmd.action === 'EditMetadata') {
      $('change').textContent = 'Review shared song';
      $('diff').replaceChildren(songDiff(snapshot.state, next, cmd.payload.song));
    }
  }
  if (cmd.action === 'UndoDraft') {
    if (snapshot.undo?.operation !== cmd.payload.operation) throw Error(titles.NoHistory);
    undoPreview(snapshot.state, prediction.state, snapshot.undo);
  }
  if (target === 'set' && (snapshot.state.studioAnnotations || prediction.state.studioAnnotations)) {
    const annotation = await import('./annotations.js');
    const delta = annotation.changes(snapshot.state, prediction.state, songLabels);
    if (['EditAnnotation', 'EditSetAnnotation'].includes(songEdit)) {
      if (!delta.childElementCount || JSON.stringify(snapshot.state.rows) !== JSON.stringify(prediction.state.rows))
        throw Error('Invalid Studio annotation preview.');
      if (cmd.action === songEdit) {
        $('change').textContent = 'Review annotation';
        $('diff').replaceChildren();
      }
    }
    if (delta.childElementCount) $('diff').append(delta);
  }
  if (cmd.action === 'SaveNotes' || (cmd.action === 'UndoDraft' && snapshot.undo.action === 'SaveNotes')) {
    const old = snapshot.state, next = prediction.state;
    noteDiff(old.notes, next.notes, 'Show default');
    next.slots.forEach((s, i) => {
      const prior = old.slots.find((slot) => slot.id === s.id);
      noteDiff(prior?.notes, s.notes, (i + 1) + ' · ' + next.rows[i].chart.title);
      const a = old.rows.find((r) => r.id === s.id)?.notes;
      const b = next.rows[i].notes;
      for (const key of Object.keys(noteNames)) {
        const role = noteKeys('guitar').includes(key) ? 'guitar' : 'singer';
        const before = noteText(key, a?.[role]?.[key]), after = noteText(key, b?.[role]?.[key]);
        if (before !== after) $('diff').append(stat('On stage · ' + (i + 1) + ' · ' + noteNames[key], before + ' → ' + after));
      }
    });
  }
  if (target === 'gig') {
    if (prediction.effects !== 0 || prediction.basedOn !== cmd.expected_revision ||
        prediction.input !== await inputHash(cmd) || prediction.digest !== await inputHash(prediction.state))
      throw Error('The review did not match the requested change. Nothing sent.');
    const actual = cmd.action === 'RecordGigTimes';
    if (gigNote(cmd.action)) {
      const prior = snapshot.state;
      const after = prediction.state;
      const undo = cmd.action === 'UndoGigAnnotation';
      if (undo && snapshot.undo?.operation !== cmd.payload.operation) throw Error(titles.NoHistory);
      // An initial save creates the private directory. Apart from that
      // envelope only the annotation list may change.
      const expected = structuredClone(prior);
      expected.directory ??= { people: {}, history: [] };
      expected.directory.annotations = after.directory?.annotations;
      if (!snapshot.catalog?.gigAnnotations || !Array.isArray(expected.directory.annotations) ||
          await inputHash(expected) !== prediction.digest)
        throw Error('The gig changed outside its notes. Refresh before editing.');
      const editor = await import('./annotations.js');
      const delta = editor.gigChanges(prior, after);
      if (!delta.childElementCount) throw Error('No gig note changed.');
      $('change').textContent = undo ? 'Undo gig annotation' : 'Review gig annotation';
      $('diff').replaceChildren(delta);
      review.addEventListener('close', () => {
        if (!review.open) $('diff').replaceChildren();
        if (trial?.cmd === cmd) trial = null;
      }, { once: true });
    } else if (actual || cmd.action === 'ScheduleGig') {
      $('change').textContent = actual ? 'Review actual times' : 'Review schedule';
      $('diff').replaceChildren(gig.review(snapshot.state, prediction.state, actual, { el, stat }));
    } else if (cmd.action === 'BindLine' || cmd.action === 'ClearLine') {
      inputs ??= await import('./inputs.js');
      $('change').textContent = cmd.action === 'BindLine' ? 'Review input' : 'Clear input';
      $('diff').replaceChildren(inputs.review(snapshot.state, prediction.state, cmd, { el, stat }));
    } else {
      $('diff').replaceChildren(directory.review(snapshot.state, prediction.state, cmd, { el, stat, display: gig.display }));
    }
  }
  if (suggestion) roomComparison(suggestion, prediction);
  if (cmd.action === 'Rebase') {
    const p = cmd.payload;
    if (offline || snapshot.state.lock || bundle?.manifest !== p.loaded || incoming?.manifest !== p.incoming ||
        p.sequence !== snapshot.state.show_seq || prediction.basedOn !== cmd.expected_revision ||
        prediction.state.published?.manifest !== p.incoming || prediction.state.active !== null ||
        prediction.state.candidate || prediction.input !== await inputHash(cmd) ||
        prediction.digest !== await inputHash(prediction.state) ||
        await inputHash(prediction.state.published.body) !== p.incoming)
      throw Error('The revision changed. Refresh and review again.');
    $('change').textContent = 'Review set revision';
    $('diff').replaceChildren(revisionPanel(bundle, incoming), el('p', detail(cmd)));
  }
  $('actions').replaceChildren(
    button('Cancel', () => review.close()),
    actionButton(retry ? 'Retry original' : 'Apply', () => commit(cmd, retry), 'solid'),
  );
  if (retry) {
    $('diff').prepend(el('p', 'No receipt found. Retry this exact change with its original ID?'));
    $('diff').append(el('code', cmd.operation_id));
    $('actions').prepend(
      actionButton('Drop retry', () =>
        locked(async () => {
          review.close();
          if (JSON.stringify(load(pendingKey())) !== JSON.stringify(retry.saved))
            throw Error('The pending change has changed. Reconcile again.');
          await reconcile(true);
        }),
      ),
    );
  }
  if (suggestion)
    $('actions').prepend(
      button('Dismiss', () => {
        if (sameSuggestion(suggestion)) store('home/dismiss', suggestion.cause);
        review.close();
        roomOptions();
      }),
    );
  review.showModal();
  $('diff').scrollTop = 0;
  $('actions').querySelector('button.solid').focus();
}
const actionButton = action;
// Browser command keys are ASCII. Match the stable JSON object order used by
// the actor. The admission hash covers the request, not its resulting state.
async function inputHash(cmd) {
  const canonical = JSON.stringify(cmd, (_, v) =>
    v && typeof v === 'object' && !Array.isArray(v)
      ? Object.fromEntries(
          Object.keys(v)
            .sort()
            .map((k) => [k, v[k]]),
        )
      : v,
  );
  return hex(await crypto.subtle.digest('SHA-256', encode(canonical)));
}
function locked(fn) {
  return navigator.locks ? navigator.locks.request('studio/1/' + pendingKey(), fn) : fn();
}
function matchesReceipt(record, receipt) {
  const cmd = record.cmd;
  return (
    receipt?.operation_id === cmd.operation_id &&
    receipt.scope === cmd.scope_id &&
    receipt.target === cmd.target_actor_id &&
    receipt.input === record.input &&
    ((receipt.status === 'committed' &&
      receipt.phase === 'committed' &&
      receipt.revision === cmd.expected_revision + 1 &&
      /^[a-f0-9]{64}$/.test(receipt.digest) &&
      (!record.expected || record.expected === receipt.digest)) ||
      (receipt.status === 'accepted' &&
        ['outbox', 'edge.inbox', 'edge.outbox', 'target.inbox'].includes(receipt.phase)) ||
      (receipt.status === 'expired' &&
        receipt.phase === 'expired' &&
        receipt.error === 'Expired' &&
        receipt.digest === null) ||
      (receipt.status === 'rejected' &&
        receipt.phase === 'rejected' &&
        typeof receipt.error === 'string'))
  );
}
function commit(cmd, retry = null) {
  return locked(() => submit(cmd, retry));
}
async function submit(cmd, retry) {
  if (review.open) review.close();
  if (cmd.scope_id !== scope || cmd.target_actor_id !== target)
    throw Error('Select the original workspace first.');
  const current = trial?.cmd.operation_id === cmd.operation_id ? trial : null;
  const tested = current?.prediction;
  const input = await inputHash(cmd);
  if ((tested && tested.input !== input) || (retry && retry.input !== input))
    throw Error('The reviewed change no longer matches. Nothing sent.');
  const record = { cmd, input, expected: tested?.digest, steps: tested?.steps };
  if (current?.suggestion) requireSuggestion(current.suggestion);
  const prior = load(pendingKey());
  if (retry ? JSON.stringify(prior) !== JSON.stringify(retry.saved) : prior)
    throw Error('Check the pending command before sending another change.');
  // A lost response needs the operation ID and original digest, never the note.
  if (privateNote(cmd.action) || (cmd.action === 'EditMetadata' && typeof cmd.payload.patch.notes === 'string')) {
    const saved = { ...record, cmd: { ...cmd, payload: null }, receiptOnly: true };
    store(pendingKey(), { ...saved, checksum: await inputHash(saved) });
  } else store(pendingKey(), record);
  let receipt;
  try {
    receipt = await send({ op: 'send', command: cmd });
  } catch (e) {
    if (matchesReceipt(record, e.data)) receipt = e.data;
    else if (
      e.status >= 400 &&
      e.status < 500 &&
      e.data?.operation_id === cmd.operation_id &&
      e.data.status === 'rejected' &&
      !e.data.phase
    ) {
      forget(pendingKey());
      await refresh();
      throw e;
    } else throw Error('No receipt. Reconcile before another change.');
  }
  await finishCommand(record, receipt);
}
async function finishCommand(record, receipt) {
  if (!matchesReceipt(record, receipt))
    throw Error('Receipt mismatch. The change is still pending.');
  const { cmd } = record;
  forget(pendingKey());
  activeCommand = cmd.operation_id;
  const failed = ['rejected', 'expired'].includes(receipt.status);
  if (!failed && ['Add', 'AddActor', 'Duplicate'].includes(cmd.action))
    selected = cmd.operation_id;
  if (!failed && cmd.action === 'EditSection' && editingSections) {
    const order = trial?.prediction.state.charts[cmd.payload.song]?.arrangement?.order;
    selected = order?.find(v => v.id.startsWith(cmd.operation_id + '.'))?.id ?? selected;
  }
  if (cmd.action === 'Cue' && !failed) {
    preview = null;
    forget('preview');
  }
  if (record.expected) {
    lastTest = {
      id: cmd.operation_id,
      action: cmd.action,
      revision: cmd.expected_revision,
      expected: record.expected,
      outcome: receipt.status,
      actual: receipt.digest,
      steps: record.steps,
    };
    store(testKey(), lastTest);
  }
  try {
    await refresh();
  } catch {
    throw Error(cmd.action + ' ' + receipt.status + '. Refresh to reload the workspace.');
  }
  if (failed) return say(titles[receipt.error] || receipt.error, true);
  say(
    receipt.status === 'accepted'
      ? 'Queued. Open Trace to step or resume.'
      : cmd.action + ' committed at r' + receipt.revision + '.',
  );
}
$('retry').onclick = () => run(() => locked(() => reconcile()));
async function reconcile(drop = false) {
  const saved = load(pendingKey());
  if (!saved) return refresh();
  // Older clients persisted only the command. They still require receipt
  // comparison and a fresh, explicit review if no receipt exists.
  const cmd = saved.cmd ?? saved;
  const { checksum, ...fields } = saved;
  if (saved.receiptOnly && ((!privateNote(cmd.action) && cmd.action !== 'EditMetadata') || cmd.payload !== null ||
      checksum !== await inputHash(fields)))
    throw Error('Damaged Studio receipt. Nothing sent.');
  const input = saved.receiptOnly ? saved.input : await inputHash(cmd);
  if (
    cmd.scope_id !== scope ||
    cmd.target_actor_id !== target ||
    !/^[0-9a-f-]{36}$/.test(cmd.operation_id) ||
    (saved.cmd && saved.input !== input)
  )
    throw Error('The saved change is damaged. Nothing sent.');
  const record = { cmd, input, expected: saved.expected, steps: saved.steps, saved };
  let receipt;
  try {
    receipt = await api('/v1/receipts/' + cmd.operation_id + '?scope=' + scope);
  } catch (e) {
    if (e.status !== 404 || e.data !== null) throw e;
    if (saved.receiptOnly) {
      forget(pendingKey());
      await refresh();
      throw Error('No receipt. Studio did not save a local note. ' +
        (gigNote(cmd.action) ? 'Review the gig again.' :
          cmd.action === 'EditSetAnnotation' ? 'Review the set again.' : 'Review the song again.'));
    }
    if (drop) {
      forget(pendingKey());
      say('No receipt. Local retry removed.');
      return;
    }
    await refresh();
    if (offline) throw Error('Reconnect to verify the original revision.');
    if (
      cmd.expected_revision !== snapshot.revision ||
      cmd.authority_epoch !== snapshot.epoch ||
      cmd.graph_revision !== snapshot.graph
    ) {
      forget(pendingKey());
      throw Error('No receipt. The original revision changed. Preview again.');
    }
    return reviewCommand(cmd, false, record);
  }
  return finishCommand(record, receipt);
}
async function control(mode, action, equals) {
  await send({ op: 'control', mode, action, equals });
  let rejection;
  if (lastTest?.outcome === 'accepted') {
    const r = await api('/v1/receipts/' + lastTest.id + '?scope=' + scope);
    lastTest.outcome = r.status;
    if (['rejected', 'expired'].includes(r.status)) rejection = r.error;
    lastTest.actual = r.digest;
    store(testKey(), lastTest);
  }
  await refresh();
  if (rejection) return say(titles[rejection] || rejection, true);
  say('Domain ' + (snapshot.paused ? 'paused' : 'running') + '. ' + snapshot.pending + ' pending.');
}
function words(chart) {
  if (chart.arrangement) return sections.display(chart);
  if (chart.chordAnchors) return sections.flat(chart);
  const line = el('div', null, 'words');
  for (const word of chart.words) {
    const span = el('span');
    span.dataset.word = word.id;
    const chord = chart.chords[word.id];
    if (chord) span.append(el('b', chord));
    span.append(document.createTextNode(word.text));
    line.append(span);
  }
  return line;
}
function tree(root, nodes) {
  return {
    nodes: [root, ...nodes],
    layout: 'tree',
    edges: nodes.map((n) => [root.id, n.id, false]),
  };
}
const renderers = {
  'bandplan.gig/1': (s) => inputView ? inputs.model(s, snapshot.catalog.inputs) : snapshot.catalog ? directory.extend(gig.model(s), s) : gig.model(s),
  'bandplan.set/1': (s) => {
    if (child) {
      const item = s.rows.find((r) => r.id === child);
      if (item && editingSections && item.chart.arrangement)
        return sections.model(item.chart);
      if (item)
        return tree(
          {
            id: child,
            name: item.chart.title,
            label: 'Chart r' + item.chart.revision,
            detail: item.bpm + ' BPM',
          },
          [
            {
              id: 'guitar',
              name: 'Guitar',
              label: item.guitarSource,
              detail: item.guitar + '% reverb',
            },
            { id: 'vocal', name: 'Vocal', label: 'Gig default', detail: item.vocal + '% reverb' },
          ],
        );
      child = '';
    }
    return tree(
      { id: 'root', label: 'Set draft', name: 'Brunch', detail: s.rows.length + ' occurrences' },
      s.rows.map((r, i) => ({
        id: r.id,
        label: 'Song ' + (i + 1) + ' / ' + r.bpm + ' BPM',
        name: r.chart.title,
        detail: 'Guitar ' + r.guitar + '%   Vocal ' + r.vocal + '%',
      })),
    );
  },
  'thermostat/1': (s) =>
    tree({ id: 'root', label: 'Thermostat', name: 'Studio', detail: s.heat ? 'Heating' : 'Idle' }, [
      { id: 'room', label: 'Sensor', name: s.room + ' °C', detail: 'Room temperature' },
      { id: 'target', label: 'Controller', name: s.target + ' °C', detail: 'Target temperature' },
    ]),
  'handler/1': (s) => handler?.model() ?? ({
    nodes: Object.entries(s.draft.nodes).map(([id, name], i) => ({
      id,
      label: 'Node ' + (i + 1),
      name,
      detail: 'Number',
    })),
    edges: Object.entries(s.draft.edges).map(([from, to]) => [from, to, false]),
  }),
};
function traceModel() {
  const events = snapshot.trace;
  const id = events.some((e) => e.operation_id === activeCommand)
    ? activeCommand
    : events.at(-1)?.operation_id;
  const rows = events.filter((e) => e.operation_id === id);
  const phases = ['outbox', 'edge.inbox', 'edge.outbox', 'target.inbox'];
  const lastReached = phases.findLast((p) => rows.some((e) => e.step === p));
  const terminal = rows.find((e) => ['committed', 'rejected', 'expired'].includes(e.step));
  const stopped = terminal && terminal.step !== 'committed';
  const names = ['Editor', 'Exchange', 'Route', 'Target'];
  const nodes = phases.map((p, i) => {
    const event = rows.find((e) => e.step === p);
    const end = p === lastReached && terminal;
    return {
      id: p,
      name: names[i],
      label: p,
      detail: end
        ? end.error || 'Committed r' + end.revision
        : event
          ? 'Tick ' + event.clock
          : stopped
            ? 'Skipped'
            : 'Waiting',
      reached: !!event,
    };
  });
  return { nodes, edges: phases.slice(1).map((p, i) => [phases[i], p, nodes[i + 1].reached]) };
}
function pick(id) {
  selected = id;
  liveScene?.mark(id);
  inspect();
}
function enter(id) {
  if (tab === 'Structure' && scope === 'brunch' && snapshot.state.rows.some((r) => r.id === id))
    run(() => go('Structure', scope, id, 'guitar'));
  else pick(id);
}
function render() {
  liveScene?.dispose();
  liveScene = null;
  $('mode').textContent = offline
    ? 'Offline'
    : snapshot.paused
      ? 'Paused'
      : snapshot.breakpoint
        ? 'Breakpoint armed'
        : 'Local sandbox';
  $('revision').textContent =
    'r' + snapshot.revision + (offline ? '' : ' / ' + snapshot.pending + ' pending');
  if (!offline && snapshot.queue?.ordinaryFull)
    $('revision').textContent = 'r' + snapshot.revision + ' / Edit queue full';
  if (snapshot.quarantine)
    $('revision').textContent += ' / ' + snapshot.quarantine.count + ' quarantined';
  $('tabs').replaceChildren(
    ...tabs
      .filter((t) => t === 'Gig' ? snapshot.gigSchedule === 1 && scope === 'brunch' : scope === 'brunch' || t !== 'Rehearsal')
      .map((t) => {
        const b = action(t, () => go(t, scope, t === 'Trace' && ['gig','logic'].includes(target) ? target : ''));
        b.setAttribute('aria-pressed', t === tab);
        b.disabled = offline && t !== 'Rehearsal';
        return b;
      }),
  );
  $('crumb').replaceChildren(
    child ? action(rootName, () => go('Structure')) : el('span', rootName),
  );
  if (child)
    $('crumb').append(
      el('span', '/ ' + (snapshot.state.rows.find((r) => r.id === child)?.chart.title || 'Chart')),
    );
  if (target === 'logic' && tab === 'Trace') $('crumb').append(el('span','/ Handler trace'));
  if (editingSections) $('crumb').append(el('span', '/ Sections'));
  if (inputView) $('crumb').replaceChildren(action('Gig', () => go('Gig')), el('span', '/ Inputs'));
  else if (target === 'gig') $('crumb').append(el('span', tab === 'Trace' ? '/ Gig trace' : '/ Gig'));
  $('view').replaceChildren();
  track.replaceChildren();
  surface.replaceChildren();
  if (tab === 'Rehearsal') {
    rehearsal();
    return;
  }
  model =
    tab === 'Trace'
      ? traceModel()
      : renderers[snapshot.kind]?.(snapshot.state) || {
          nodes: [{ id: target, name: target, label: snapshot.kind, detail: 'Read only' }],
          edges: [],
        };
  if (!model.nodes.some((n) => n.id === selected))
    selected = model.nodes.findLast((n) => n.reached)?.id ?? model.nodes.at(-1)?.id;
  $('view').append(
    action(list ? 'Scene' : 'List', () => {
      list = !list;
      render();
    }),
    action('Fit', () => liveScene.fit()),
    action('Refresh', refresh),
  );
  if (tab === 'Gig' && snapshot.catalog?.gigAnnotations && !inputView) {
    $('view').append(action('Gig notes', async () => {
      const editor = await import('./annotations.js');
      editor.editGig(snapshot, { inspector, field, input, select, action, row, propose, inspect });
      say('Review each change before saving it to this gig.');
    }));
  }
  if (tab === 'Gig' && snapshot.catalog?.inputs && !inputView)
    $('view').append(action('Inputs', () => go('Gig', scope, 'inputs'), 'solid'));
  if (tab === 'Structure' && scope === 'brunch' && snapshot.undo) {
    $('view').append(
      action('Undo last edit', () => propose('UndoDraft', { operation: snapshot.undo.operation })),
    );
  }
  if (tab === 'Handler' && handler) handler.tools($('view'), palette);
  else if (tab === 'Handler') $('view').append(action('Add actor', palette, 'solid'));
  else if (tab === 'Structure' && scope === 'brunch' && !child)
    $('view').append(
      action('Publish show', () => {
        const payload = { profile: 'brunch.synthetic/1' };
        if (snapshot.state.published) {
          if (!snapshot.revisionReview) throw Error('The running Studio needs revision review support. The loaded show is unchanged.');
          payload.basedOn = snapshot.state.published.manifest;
        }
        return propose('Publish', payload);
      }, 'solid'),
    );
  liveScene = scene(surface, model, selected, pick, enter, [scope, tab, inputView ? 'inputs' : editingSections ? child + '/sections' : child].join('/'), list);
  if (!model.nodes.length) surface.append(el('p', 'Press Space to add the first actor.', 'empty'));
  const event = snapshot.trace.at(-1);
  track.append(el('strong', event ? event.action : 'No commands yet'));
  if (event)
    track.append(
      el('span', event.error || event.step),
      action('Inspect trace', () => go('Trace', scope, ['logic','gig'].includes(target) ? target : '')),
    );
  if (tab === 'Trace' || snapshot.paused) {
    track.replaceChildren(
      action(
        snapshot.paused ? 'Resume' : 'Pause',
        () => control(snapshot.paused ? 'resume' : 'pause'),
        'solid',
      ),
      action('Step', () => control('step'), '', !snapshot.paused || !snapshot.pending),
      el('span', !snapshot.pending && snapshot.queue?.unconfirmed
        ? snapshot.queue.unconfirmed.toLocaleString('en-US') + ' unconfirmed'
        : snapshot.pending + ' pending'),
    );
    if (snapshot.breakpoint) track.append(el('span', 'Break on ' + snapshot.breakpoint));
  }
  inspect();
}
const lines = new Map([
  ['brunch.guitar', 'Guitar'],
  ['brunch.vocal', 'Vocal'],
]);
const instruments = new Map([
  ['Guitar', 'Guitar'], ['Bass', 'Bass'], ['Drums', 'Drums'], ['Keys', 'Keys'],
  ['brunch.steel', 'Steel-string acoustic'], ['brunch.nylon', 'Nylon-string acoustic'],
  ['brunch.electric', 'Electric guitar'],
]);
const recordOf = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);
function validNotes(notes) {
  const text = (s, n) =>
    typeof s === 'string' && s.length && s.trim() === s && encode(s).length <= n &&
    !/[\u0000-\u001f\u007f-\u009f\u2028-\u202e\u2066-\u2069]/u.test(s);
  const someFields = (v, test) =>
    recordOf(v) && Object.keys(v).length > 0 && Object.entries(v).every(([k, x]) => test(k, x));
  return someFields(notes, (role, values) => someFields(values, (k, v) => {
    if (role === 'singer') return ['entrance', 'phrasing'].includes(k) && text(v, 96);
    if (role !== 'guitar') return false;
    if (k === 'capo') return Number.isInteger(v) && v >= 0 && v <= 24;
    if (k === 'tuning') return text(v, 40);
    if (k !== 'instrument' || !recordOf(v) || Object.keys(v).length !== 1) return false;
    const [kind, value] = Object.entries(v)[0];
    return instruments.has(value) && kind === (value.startsWith('brunch.') ? 'id' : 'category');
  }));
}
const noteNames = {
  capo: 'Capo', tuning: 'Tuning', instrument: 'Instrument', entrance: 'Entrance', phrasing: 'Phrasing',
};
const noteKeys = (role) =>
  role === 'guitar' ? ['capo', 'tuning', 'instrument'] : ['entrance', 'phrasing'];
function noteText(k, v) {
  if (v === undefined) return 'Unset';
  if (k === 'capo') return v === 0 ? 'No capo' : 'Capo ' + v;
  if (k === 'instrument') return instruments.get(v.category ?? v.id);
  return v;
}
function stageNotes(song, role, preview) {
  if (role !== 'Guitar' && role !== 'Vocal') return;
  const key = role === 'Guitar' ? 'guitar' : 'singer';
  const values = song?.notes?.[key];
  if (!values) return;
  const content = noteKeys(key).filter((k) => k in values).map((k) => {
    const label = ['tuning', 'entrance', 'phrasing'].includes(k) ? noteNames[k] + ' · ' : '';
    return label + noteText(k, values[k]);
  });
  surface.append(el('p', content.join('  /  '), preview ? 'stage-next' : 'stage-notes'));
}
function noteDiff(a, b, label) {
  const items = [];
  for (const role of ['guitar', 'singer']) {
    for (const k of noteKeys(role)) {
      const old = a?.[role]?.[k], next = b?.[role]?.[k];
      if (JSON.stringify(old) === JSON.stringify(next)) continue;
      const describe = (v) => v === undefined ? (label === 'Show default' ? 'Unset' : 'Inherit') : noteText(k, v);
      items.push(stat(noteNames[k], describe(old) + ' → ' + describe(next)));
    }
  }
  if (items.length) $('diff').append(el('strong', label), ...items);
}
let notesSlot, notesLayer = 'slot', notesRole = 'guitar';
function notesInspector(s, r) {
  const slot = s.slots.find((item) => item.id === r.id);
  const local = notesLayer === 'slot';
  const authored = (local ? slot : s).notes?.[notesRole] || {};
  const base = s.notes?.[notesRole] || {};
  const layer = select('notes-layer', [['slot', 'This occurrence'], ['show', 'Show default']], notesLayer);
  const role = select('notes-role', [['guitar', 'Guitar'], ['singer', 'Singer']], notesRole);
  layer.onchange = () => { notesLayer = layer.value; inspect(); };
  role.onchange = () => { notesRole = role.value; inspect(); };
  inspector.append(
    row(el('h2', 'Performer notes'), action('Back to song', () => { notesSlot = null; inspect(); })),
    stat(r.chart.title, 'Occurrence ' + (s.rows.indexOf(r) + 1)),
    field('Role', role), field('Edit', layer),
  );
  const controls = new Map();
  for (const k of noteKeys(notesRole)) {
    const v = authored[k];
    const inherit = local ? 'Show · ' + noteText(k, base[k]) : 'Unset';
    const source = v !== undefined ? (local ? 'Occurrence' : 'Show') : local && k in base ? 'Show' : 'Unset';
    const id = 'notes-' + k;
    let control;
    if (k === 'capo') {
      control = select(id, [['', inherit], ...Array.from({ length: 25 }, (_, n) => [n, noteText(k, n)])], v ?? '');
    } else if (k === 'instrument') {
      control = select(id, [['', inherit], ...instruments], v?.id ?? v?.category ?? '');
    } else {
      control = input(id, v ?? '');
      control.placeholder = inherit;
    }
    controls.set(k, control);
    inspector.append(field(noteNames[k] + ' · ' + source, control));
  }
  const save = () => {
    const notes = {};
    for (const [k, control] of controls) {
      const v = control.value.trim();
      if (!v) continue;
      if (k === 'capo') notes.capo = Number(v);
      else if (k === 'instrument') notes.instrument = v.startsWith('brunch.') ? { id: v } : { category: v };
      else notes[k] = v;
      if (!validNotes({ [notesRole]: { [k]: notes[k] } })) {
        control.focus();
        return say(noteNames[k] + ' needs one line of up to ' + (k === 'tuning' ? 40 : 96) + ' UTF-8 bytes.', true);
      }
    }
    return propose('SaveNotes', { layer: notesLayer, slot: local ? r.id : null, role: notesRole, notes });
  };
  inspector.append(
    el('p', local ? 'Clear a field to use the show default.' : 'These settings apply wherever an occurrence has no override.', 'quiet'),
    action('Review notes', save, 'solid'),
  );
}
function validScenes(body) {
  if (!Array.isArray(body.rows) || !body.rows.every(recordOf)) return false;
  if (Object.hasOwn(body, 'studioNotes') || body.rows.some((r) => !recordOf(r.chart) ||
      Object.hasOwn(r.chart, 'notes') || Object.hasOwn(r.chart, 'studioNotes'))) return false;
  const v5 = body.schema === 'bandplan.show/5';
  if (v5) {
    const fields = new Set(['title','bpm','key','revision','words','chords','year','originalArtist',
      'copyright','provenance','arrangement','chordAnchors']);
    if (body.rows.some(r => Object.entries(r.chart).some(([k,v]) => !fields.has(k) || v == null))) return false;
  }
  const marked = body.rows.filter(r => Object.hasOwn(r.chart, 'chordAnchors'));
  if (v5 !== !!marked.length || !marked.every(r => sections.validAnchors(r.chart))) return false;
  const forbidden = ['chordSummary','summary','studioAnnotations','annotationOrphans'];
  if (forbidden.some(k => Object.hasOwn(body,k) || body.rows.some(r =>
      Object.hasOwn(r,k) || Object.hasOwn(r.chart,k)))) return false;
  const v4 = body.schema === 'bandplan.show/4';
  const withSections = body.rows.filter(r => Object.hasOwn(r.chart, 'arrangement'));
  if ((!v5 && v4 !== (withSections.length > 0)) || !withSections.every(r => sections.valid(r.chart))) return false;
  const v3 = body.schema === 'bandplan.show/3';
  const withNotes = body.rows.filter((r) => Object.hasOwn(r, 'notes'));
  if ((!v4 && !v5 && v3 !== (withNotes.length > 0)) || !withNotes.every((r) => validNotes(r.notes))) return false;
  if (body.schema === 'bandplan.show/1') return !Object.hasOwn(body, 'mix');
  const record = recordOf;
  const mix = body.mix;
  if (
    (!v3 && !v4 && !v5 && body.schema !== 'bandplan.show/2') ||
    body.inputs?.profile !== 'brunch.synthetic/1' ||
    body.inputs.mixer !== 'desk' ||
    body.inputs.format !== 'pcm24' ||
    body.inputs.rate !== 48000 ||
    body.inputs.frames !== 96 ||
    !Array.isArray(body.inputs.lines) ||
    body.inputs.lines.length !== lines.size ||
    ![...lines].every(([id, role], i) => {
      const route = body.inputs.lines[i];
      return (
        route?.id === id &&
        route.role === role &&
        route.strip === i + 1 &&
        route.source === (i === 0 ? 'A' : 'B') &&
        route.channel === 1
      );
    }) ||
    !Array.isArray(body.rows) ||
    !body.rows.length ||
    body.rows.length > 128 ||
    new Set(body.rows.map((r) => r.id)).size !== body.rows.length
  ) return false;
  if ((v3 || v4 || v5) && !Object.hasOwn(body, 'mix')) return true;
  if (
    !record(mix) ||
    Object.keys(mix).length !== 2 ||
    !record(mix.defaults) ||
    !record(mix.slots)
  )
    return false;
  const patches = Object.entries(mix.slots);
  const valid = (scene) =>
    record(scene) &&
    Object.entries(scene).every(
      ([id, patch]) =>
        lines.has(id) &&
        record(patch) &&
        Object.keys(patch).length &&
        Object.entries(patch).every(([field, v]) =>
          field === 'mute'
            ? typeof v === 'boolean'
            : field === 'gainTenthsDb' && Number.isInteger(v) && v >= -600 && v <= 0 && v % 5 === 0,
        ),
    );
  return (
    valid(mix.defaults) &&
    (patches.length || Object.keys(mix.defaults).length) &&
    patches.every(
      ([id, scene]) =>
        body.rows.some((r) => r.id === id) && valid(scene) && Object.keys(scene).length,
    )
  );
}
function resolveMix(base, patch, line) {
  const value = (key, fallback) => {
    if (patch?.[line]?.[key] !== undefined) return [patch[line][key], 'Occurrence'];
    if (base?.[line]?.[key] !== undefined) return [base[line][key], 'Show'];
    return [fallback, 'Safe default'];
  };
  const [db, gainSource] = value('gainTenthsDb', -120),
    [mute, muteSource] = value('mute', false);
  return { db: db / 10, mute, gainSource, muteSource };
}
let mixerSlot,
  mixLayer = 'slot',
  mixLine = 'brunch.guitar';
function mixerInspector(s, r) {
  const slot = s.slots.find((item) => item.id === r.id);
  const forSlot = mixLayer === 'slot';
  const patch = (forSlot ? slot.mix : s.mix)?.[mixLine];
  const current = resolveMix(s.mix, slot.mix, mixLine);
  const editing = forSlot ? current : resolveMix(s.mix, null, mixLine);
  const layer = select(
    'mix-layer',
    [
      ['slot', 'This occurrence'],
      ['show', 'Show default'],
    ],
    mixLayer,
  );
  const line = select('mix-line', lines, mixLine);
  layer.onchange = () => {
    mixLayer = layer.value;
    inspect();
  };
  line.onchange = () => {
    mixLine = line.value;
    inspect();
  };
  const gain = input('mix-gain', editing.db, 'number');
  const mute = select(
    'mix-mute',
    [
      ['false', 'Unmuted'],
      ['true', 'Muted'],
    ],
    String(editing.mute),
  );
  gain.min = -60;
  gain.max = 0;
  gain.step = 0.5;
  gain.required = true;
  const save = (field, value) =>
    propose('SaveScene', {
      layer: mixLayer,
      ...(forSlot ? { slot: r.id } : {}),
      line: mixLine,
      field,
      value,
    });
  inspector.append(
    row(
      el('h2', 'Mixer scene'),
      action('Back to song', () => {
        mixerSlot = null;
        inspect();
      }),
    ),
    stat(r.chart.title, 'Occurrence ' + (s.rows.indexOf(r) + 1)),
    field('Line', line),
    stat('Gain · ' + current.gainSource, current.db.toFixed(1) + ' dB'),
    stat('Mute · ' + current.muteSource, current.mute ? 'Muted' : 'Unmuted'),
    field('Edit', layer),
    field('Gain (dB)', gain),
    row(
      action(
        'Review gain',
        () => gain.reportValidity() && save('gainTenthsDb', gain.valueAsNumber * 10),
        'solid',
      ),
      action('Reset gain', () => save('gainTenthsDb', null), '', patch?.gainTenthsDb === undefined),
    ),
    field('Mute setting', mute),
    row(
      action('Review mute', () => save('mute', mute.value === 'true'), 'solid'),
      action('Reset mute', () => save('mute', null), '', patch?.mute === undefined),
    ),
  );
}
function setAnnotations(state, slot) {
  if (!snapshot.setAnnotations) return;
  const missing = state.studioAnnotations?.filter(a => !a.song && state.annotationOrphans?.includes(a.id)).length;
  if (missing) inspector.append(el('p', 'Missing occurrence. Choose a new target in Set annotations.', 'alert'));
  const open = async (target) => {
    const editor = await import('./annotations.js');
    editor.edit(state, undefined, songLabels, { inspector, field, input, select, action, row, propose, inspect }, target);
  };
  if (!slot || missing) inspector.append(action('Set annotations', () => open()));
  if (slot) inspector.append(action('Occurrence annotations', () => open(slot)));
}
function inspect() {
  inspector.replaceChildren();
  if (tab === 'Gig') {
    const ui = { el, field, input, select, stat, action, inspector, propose, pick, display: gig.display };
    if (inputView) return inputs.inspect(snapshot, selected, {
      ...ui, api, authenticated, verify, inputHash, people: () => go('Gig', scope, '', 'people'),
    });
    if (snapshot.catalog && ['venue','people','history'].includes(selected))
      return directory.inspect(snapshot.state, selected, snapshot.catalog, ui);
    return gig.inspect(snapshot.state, selected, ui);
  }
  if (tab === 'Trace') return tracePanel();
  if (tab === 'Handler') return handler ? handler.panel(selected) : handlerPanel();
  if (tab === 'Tests') return testPanel();
  if (scope === 'home') return thermostatPanel();
  const s = snapshot.state,
    r = s.rows.find((item) => item.id === (child || selected));
  if (!r) {
    const songs = select(
      'catalog',
      Object.entries(s.charts).map(([id, c]) => [id, c.title]),
    );
    inspector.append(
      el('h2', 'Brunch'),
      stat('Set order', s.rows.length + ' songs'),
      field('Chart', songs),
      action('Add song', () => propose('Add', { song: songs.value }), 'solid'),
    );
    setAnnotations(s);
    return;
  }
  const index = s.rows.indexOf(r);
  if (child && editingSections) return sections.inspect(s, r, selected, {
    inspector, action, field, input, select, stat, row, propose, placement: snapshot.chordAnchors,
    close: () => { editingSections = false; selected = 'guitar'; render(); },
  });
  if (!child && mixerSlot === r.id) return mixerInspector(s, r);
  if (!child && notesSlot === r.id) return notesInspector(s, r);
  inspector.append(
    el('h2', r.chart.title),
    stat('Occurrence', index + 1 + ' of ' + s.rows.length),
    child && r.chart.arrangement ? el('small', sections.summary(r.chart)) : words(r.chart),
  );
  if (!child) {
    inspector.append(
      row(
        action('Duplicate', () => propose('Duplicate', { slot: r.id })),
        action('Open chart', () => go('Structure', scope, r.id, 'guitar')),
      ),
      row(
        action(
          'Move up',
          () => propose('Move', { slot: r.id, before: s.rows[index - 1].id }),
          '',
          !index,
        ),
        action(
          'Move down',
          () => propose('Move', { slot: r.id, before: s.rows[index + 2]?.id ?? null }),
          '',
          index === s.rows.length - 1,
        ),
      ),
    );
  }
  const wet = input('wet', r.guitar, 'number');
  wet.min = 0;
  wet.max = 100;
  inspector.append(
    el('h3', 'Mix'),
    field('Guitar reverb (%)', wet),
    stat('Vocal reverb', r.vocal + '%'),
    row(
      action(
        'Review mix',
        () => propose('SetReverb', { slot: r.id, wet: wet.valueAsNumber }),
        'solid',
      ),
      action(
        'Inherit',
        () => propose('ResetReverb', { slot: r.id }),
        '',
        r.guitarSource === 'Gig default',
      ),
    ),
  );
  if (!child)
    inspector.append(
      action('Mixer scene', () => {
        notesSlot = null;
        mixerSlot = r.id;
        mixLayer = 'slot';
        inspect();
      }),
      action('Performer notes', () => {
        mixerSlot = null;
        notesSlot = r.id;
        notesLayer = 'slot';
        notesRole = 'guitar';
        inspect();
      }),
    );
  if (child) {
    if (snapshot.chordAnchors) inspector.append(sections.summaryLine(r.chart));
    if (snapshot.songMetadata) inspector.append(
      action('Edit shared song', async () => {
        const editor = await import('./metadata.js');
        editor.edit(s, r.song, songLabels, { inspector, el, field, input, action, stat, propose, inspect });
      }),
    );
    if (snapshot.songSections) inspector.append(action('Song sections', () => {
      editingSections = true;
      selected = r.chart.arrangement?.order[0].id || 'guitar';
      render();
    }, 'solid'));
    if (snapshot.songAnnotations) {
      const missing = s.studioAnnotations?.filter(a => a.song === r.song && s.annotationOrphans?.includes(a.id)).length;
      if (missing) inspector.append(el('p', 'Choose a new target for ' + missing + ' Studio annotation' + (missing === 1 ? '' : 's') + '.', 'alert'));
      inspector.append(action('Studio annotations', async () => {
        const editor = await import('./annotations.js');
        editor.edit(s, r.song, songLabels, { inspector, field, input, select, action, row, propose, inspect });
      }));
    }
    if (!r.chart.arrangement) {
      const anchors = select(
        'anchor',
        r.chart.words.map((w) => [w.id, w.text]),
        r.chart.words.find((w) => r.chart.chords[w.id])?.id,
      );
      const text = input('word', '');
      inspector.append(
        el('h3', 'Chart words'),
        field('Selected word', anchors),
        field('Insert before', text),
        row(
          action('Insert word', () =>
            propose('InsertWord', { song: r.song, before: anchors.value, text: text.value }),
          ),
          action('Delete word', () => propose('RemoveWord', { song: r.song, word: anchors.value })),
        ),
      );
      if (snapshot.chordAnchors) {
        const controls = el('div');
        anchors.onchange = () => controls.replaceChildren(sections.chordControls(
          s, r.song, anchors.value, {action,field,input,select,propose}));
        anchors.onchange();
        inspector.append(controls);
      } else for (const orphan of s.orphans.filter((o) => o.song === r.song)) {
        inspector.append(
          el('p', orphan.chord + ' needs a new anchor.', 'alert'),
          action('Reattach ' + orphan.chord, () =>
            propose('AttachChord', {
              song: r.song,
              word: anchors.value,
              chord: orphan.chord,
              orphan: orphan.id,
            }),
          ),
        );
      }
    }
    const bpm = input('tempo', r.bpm, 'number');
    inspector.append(
      el('h3', 'Tempo override'),
      field('BPM', bpm),
      action('Set tempo', () => propose('SetTempo', { slot: r.id, bpm: bpm.valueAsNumber })),
    );
  } else {
    setAnnotations(s, r.id);
    inspector.append(action('Remove from set', () => propose('Remove', { slot: r.id })));
  }
  inspector.append(
    el('h3', 'Reference'),
    stat('Guitar source', r.guitarSource),
    el('code', 'Slot ' + r.id),
    el('code', 'Chart ' + r.pin.slice(0, 20)),
  );
}
// The target revision fences a write. The two simulated readings identify
// the reason for a suggestion. A repeated reading changes only the former.
function roomSuggestion() {
  if (scope !== 'home' || target !== 'room' || tab !== 'Structure') return null;
  const session = roomSubscription();
  if (!session) return null;
  const {room, target: setPoint, heat} = snapshot.state;
  if (!heat || setPoint <= 5) return null;
  const cause = JSON.stringify(['lower/1', room, setPoint]);
  const dismissed = load('home/dismiss');
  if (dismissed === cause || dismissed === snapshot.revision) return null;
  return {room, target: setPoint, cause, session, revision: snapshot.revision};
}
function roomSubscription() {
  const saved = load('home/observe');
  // Older editors stored true. Each new opt-in gets a fresh identity so a
  // delayed test cannot revive a proposal across a stop and restart.
  return saved === true || (typeof saved === 'string' && /^room:[a-f0-9-]{36}$/.test(saved)) ? saved : null;
}
function sameSuggestion(original) {
  const current = roomSuggestion();
  return current && current.session === original.session &&
    current.cause === original.cause && current.revision === original.revision;
}
function requireSuggestion(original) {
  if (!sameSuggestion(original)) throw Error('Suggestion closed. Nothing sent.');
}
function roomComparison(source, result) {
  $('change').textContent = 'Lower the target by 1 °C?';
  const pair = el('div');
  pair.id = 'room-preview';
  for (const [name, degrees, heat] of [
    ['Current', source.target, true],
    ['Proposed', result.state.target, result.state.heat],
  ]) {
    const card = el('div');
    card.append(el('span', name), el('strong', degrees + ' °C'), el('span', heat ? 'Heat on' : 'Heat off'));
    pair.append(card);
  }
  const path = el('details');
  path.id = 'proposal-path';
  path.append(el('summary', 'Show test path'));
  const list = el('ol');
  for (const step of result.steps) list.append(el('li', step));
  path.append(list);
  $('diff').replaceChildren(
    stat('Simulated room', source.room + ' °C'),
    pair,
    stat('Tested on', 'r' + result.basedOn),
    stat('Live changes', 'None'),
    path,
  );
}
function thermostatPanel() {
  const s = snapshot.state;
  const targetInput = input('degrees', s.target, 'number');
  targetInput.min = 5;
  targetInput.max = 32;
  const sensor = input('sensor', s.room, 'number');
  inspector.append(
    el('h2', 'Studio thermostat'),
    stat('Heat', s.heat ? 'On' : 'Off'),
    field('Target (°C)', targetInput),
    action(
      'Review target',
      () => propose('SetTarget', { degrees: targetInput.valueAsNumber }),
      'solid',
    ),
    el('h3', 'Sensor'),
    field('Room (°C)', sensor),
    action('Set reading', () => propose('ReadSensor', { degrees: sensor.valueAsNumber })),
  );
  const options = el('div');
  options.id = 'room-options';
  inspector.append(options);
  roomOptions();
}
function roomOptions() {
  const panel = $('room-options');
  if (!panel) return;
  const opt = input('monitor', 'opt', 'checkbox');
  opt.checked = !!roomSubscription();
  opt.onchange = () => {
    const chosen = opt.checked;
    opt.checked = !chosen;
    $('change').textContent = chosen ? 'Enable room suggestions?' : 'Stop room suggestions?';
    $('diff').replaceChildren(el('p', 'This device uses only the two simulated temperatures.'));
    $('actions').replaceChildren(
      button('Cancel', () => review.close()),
      button(
        'Apply',
        () => {
          store('home/observe', chosen ? 'room:' + crypto.randomUUID() : false);
          if (!chosen) forget('home/dismiss');
          review.close();
          roomOptions();
        },
        'solid',
      ),
    );
    review.showModal();
  };
  panel.replaceChildren(el('h3', 'Local suggestions'), field('Compare simulated readings', opt));
  const suggestion = roomSuggestion();
  if (suggestion) panel.append(
    action('Test a lower target', () => {
      requireSuggestion(suggestion);
      say('Testing a lower target…');
      return propose('SetTarget', { degrees: suggestion.target - 1 }, suggestion);
    }),
  );
}
window.addEventListener('storage', (event) => {
  if (event.storageArea !== localStorage || ![null, 'studio/1/home/observe', 'studio/1/home/dismiss'].includes(event.key)) return;
  if (!$('room-options')) return;
  if (review.open && $('room-preview') && !sameSuggestion(trial.suggestion)) {
    review.close();
    say('Suggestion closed. Nothing sent.');
  }
  roomOptions();
});
function palette() {
  const search = $('search');
  if (handler && !handler.editing()) return;
  const choices = handler?.kinds ?? ['Input', 'Double', 'Increment', 'Validate', 'Return'];
  const draw = () => {
    const query = search.value.toLowerCase().replaceAll(' ', '');
    const match = choices.filter((name) => name.toLowerCase().includes(query));
    $('options').replaceChildren(
      ...match.map((kind) =>
        action(kind === 'ReadState' ? 'Read state' : kind, () => {
          $('palette').close();
          return propose('AddActor', { kind });
        }),
      ),
    );
  };
  search.value = '';
  search.oninput = draw;
  search.onkeydown = (e) => {
    if (e.key === 'Enter') $('options').querySelector('button')?.click();
  };
  draw();
  $('palette').showModal();
  search.focus();
}
function handlerPanel() {
  const s = snapshot.state;
  const entries = Object.entries(s.draft.nodes);
  inspector.append(
    el('h2', 'Numeric handler'),
    stat('Published', s.revision ? 'r' + s.revision : 'Draft only'),
  );
  if (entries.length) {
    const choices = entries.map(([id, k], i) => [id, i + 1 + '  ' + k]);
    const from = select('from', choices, selected);
    const to = select('to', choices, entries.find(([id]) => id !== selected)?.[0]);
    inspector.append(
      field('Output', from),
      field('Input', to),
      row(
        action(
          'Connect',
          () => propose('Connect', { source: from.value, target: to.value }),
          'solid',
        ),
        action('Remove', () => propose('RemoveActor', { id: selected })),
      ),
    );
  }
  inspector.append(
    row(
      action('Undo', () => propose('Undo'), '', !s.undo.length),
      action('Publish handler', () => propose('PublishHandler'), '', !entries.length),
    ),
  );
  const value = input('run-value', 5, 'number');
  inspector.append(
    el('h3', 'Test input'),
    field('Value', value),
    row(
      action('Test draft', async () => {
        const result = await send({
          op: 'test',
          command: envelope('TestHandler', { input: value.valueAsNumber }),
        });
        $('result').textContent = 'Draft result ' + result.state.result;
      }),
      action(
        'Run published',
        () => propose('RunHandler', { input: value.valueAsNumber }),
        '',
        !s.revision,
      ),
    ),
  );
  const result = el(
    'p',
    s.result == null ? 'No saved result' : 'Saved result ' + s.result,
    'value',
  );
  result.id = 'result';
  inspector.append(result);
}
function tracePanel() {
  const queue = snapshot.queue;
  if (queue && (queue.unconfirmed || queue.ordinaryFull)) {
    const usage = el('details');
    usage.id = 'queue-usage';
    usage.open = queue.ordinaryFull;
    const number = (value) => value.toLocaleString('en-US');
    const total = snapshot.pending + queue.unconfirmed;
    usage.append(
      el('summary', queue.ordinaryFull ? 'Edit queue full' : 'Local delivery queue'),
      stat('Pending edits', number(snapshot.pending)),
      stat('Unconfirmed changes', number(queue.unconfirmed)),
      stat('Slots used', number(total) + ' / ' + number(queue.ordinaryMessages)),
      stat('Reserved bytes', number(queue.reservedBytes) + ' / ' + number(queue.ordinaryBytes)),
    );
    if (queue.ordinaryFull) {
      usage.append(el('p', queue.unconfirmed
        ? 'Refresh after the recipient confirms a change. Existing edits stay saved.'
        : 'Finish pending edits before submitting another change.'));
    }
    inspector.append(usage);
  }
  const delay = snapshot.deliveryDelay;
  if (delay) {
    const waiting = delay.reason === 'Busy';
    const notice = el('details');
    notice.id = 'delivery-delay';
    notice.open = true;
    const heading = {
      Busy: 'Local recipient busy',
      Exhausted: 'Local delivery stopped after five retries',
      Expired: 'Local delivery expired',
      ClockInvalid: 'Check the local clock',
    };
    notice.append(el('summary', heading[delay.reason]), el('code', delay.operation));
    if (waiting) {
      const at = new Date(delay.dueMs);
      notice.append(
        stat('Retry', delay.retry + ' of 5'),
        stat('Scheduled', at.toLocaleTimeString()),
        el('p', snapshot.paused ? 'Paused until you resume.' : 'Refresh to check for a receipt.'),
      );
    } else {
      notice.append(el('p', 'No change was sent. Later changes on this route are on hold.'));
    }
    inspector.append(notice);
  }
  if (snapshot.uncertainDelivery || snapshot.deliveryFault) {
    const hold = el('details');
    hold.id = 'delivery-hold';
    hold.open = true;
    hold.append(el('summary', 'Local delivery needs review'));
    if (snapshot.uncertainDelivery) {
      hold.append(
        el('p', 'Studio will check for the receipt without resending the change.'),
        el('code', snapshot.uncertainDelivery),
      );
    } else {
      hold.append(el('p', 'Studio could not verify the local delivery records.'));
    }
    inspector.append(hold);
  }
  if (snapshot.quarantine) {
    const faults = el('details');
    faults.id = 'quarantine';
    faults.open = true;
    const { count, latest } = snapshot.quarantine;
    faults.append(el('summary', 'Quarantined (' + count + ')'));
    for (const item of latest) {
      faults.append(
        el('p', titles[item.error]),
        el('code', 'r' + item.revision + ' / ' + item.operation_id),
      );
    }
    if (latest.length < count) faults.append(el('p', 'Showing the latest five.'));
    faults.append(
      el('p', 'Studio skipped these commands. Review the current state before editing again.'),
    );
    inspector.append(faults);
  }
  const id = snapshot.trace.some((e) => e.operation_id === activeCommand)
    ? activeCommand
    : snapshot.trace.at(-1)?.operation_id;
  const rows = snapshot.trace.filter((e) => e.operation_id === id);
  const current = rows.find((e) => e.step === selected) || rows.at(-1);
  const choices = target === 'logic' ? ['RunHandler'] : target === 'gig' ? ['ScheduleGig', 'RecordGigTimes'] :
    scope === 'home'
      ? ['SetTarget', 'ReadSensor']
      : ['SetReverb', 'Duplicate', 'Move', 'Publish', 'Cue', 'SetTempo', 'SaveScene'];
  const [armedAction, armedValue] = (snapshot.breakpoint || '').split('=');
  const predicate = select(
    'breakpoint',
    choices.map((n) => [n, n]),
    armedAction || choices[0],
  );
  const match = input('break-value', armedValue ?? '', 'number');
  match.placeholder = 'Any value';
  const condition = field('', match);
  const fields = {
    RunHandler: ['Input equals', -2147483648, 2147483647],
    SetReverb: ['Guitar reverb equals (%)', 0, 100],
    SetTempo: ['Tempo equals (BPM)', 20, 400],
    SetTarget: ['Target equals (°C)', 5, 32],
    ReadSensor: ['Reading equals (°C)', -40, 60],
  };
  function chooseField() {
    const meta = fields[predicate.value];
    condition.hidden = !meta;
    match.disabled = !meta || snapshot.paused;
    if (meta) {
      condition.replaceChildren(document.createTextNode(meta[0]), match);
      match.min = meta[1];
      match.max = meta[2];
    }
  }
  predicate.disabled = snapshot.paused;
  predicate.onchange = () => {
    match.value = '';
    chooseField();
  };
  chooseField();
  inspector.append(
    el('h2', 'Trace'),
    field('Break before commit', predicate),
    condition,
    action(
      'Set breakpoint',
      () => {
        if (!match.reportValidity()) return;
        return control(
          'break',
          predicate.value,
          !match.disabled && match.value !== '' ? match.valueAsNumber : undefined,
        );
      },
      '',
      snapshot.paused,
    ),
  );
  if (snapshot.breakpoint && !snapshot.paused)
    inspector.append(action('Clear breakpoint', () => control('clear')));
  if (!rows.length) {
    inspector.append(el('p', 'No commands recorded.'));
    return;
  }
  inspector.append(el('h3', current.action), el('code', id));
  const committed = rows.find((e) => e.step === 'committed' && e.pin);
  if (committed && !['logic', 'gig'].includes(target)) {
    const link = el('a', 'Compare before and after', 'history-link');
    link.href = '/history.html#' + [scope, target, committed.cursor, committed.pin].join('/');
    link.target = '_blank';
    link.rel = 'noopener noreferrer';
    inspector.append(link);
  }
  for (const e of rows) {
    inspector.append(stat(e.step, e.error || 'r' + e.revision + ' / tick ' + e.clock));
  }
  if (committed?.delivery) {
    const { state, ordinal, changed, receipt } = committed.delivery;
    const label = { confirmed: 'Received', queued: 'Waiting', unknown: 'Needs review' };
    const details = el('details');
    details.id = 'local-delivery';
    const held = delay?.operation === id && delay.reason !== 'Busy';
    details.append(
      el('summary', 'Local change · ' + (held ? 'On hold' : label[state])),
      stat('Position', String(ordinal)),
      stat('Changed fields', changed.includes('$') ? 'Whole state' : changed.join(', ') || 'None'),
    );
    if (receipt) details.append(el('code', receipt));
    inspector.append(details);
  }
  const cursor = input('cursor', rows.at(-1).cursor, 'number');
  cursor.min = 0;
  cursor.max = snapshot.cursor;
  const replay = el('div');
  replay.id = 'replay';
  inspector.append(
    field('Replay through event', cursor),
    action('Replay', async () => {
      const v = await api(
        endpoint() + '/actors/' + target + '/replay?cursor=' + cursor.valueAsNumber,
      );
      replay.replaceChildren(
        stat('Restored', 'r' + v.revision),
        stat('External effects', v.effects),
        el('code', v.digest.slice(0, 20)),
      );
      if (v.state.rows)
        for (const r of v.state.rows) replay.append(stat(r.chart.title, r.guitar + '% guitar'));
      else if (target === 'logic') {
        replay.append(stat('Published', 'r' + v.state.revision),
          stat('Saved result', v.state.result ?? 'None'));
        for (const [key, number] of Object.entries(v.state.memory || {}))
          replay.append(stat('Saved · ' + key, number));
        for (const step of v.state.execution?.path || [])
          replay.append(stat(v.state.published.nodes[step.id], step.arm || step.value));
      } else if (target === 'gig') {
        const schedule = v.state.schedule;
        replay.append(stat('Venue zone', schedule?.zone || 'Unscheduled'));
        if (schedule) replay.append(stat('Duration', schedule.durationMinutes + ' min'));
      } else replay.append(stat('Target', v.state.target + ' °C'));
    }),
    replay,
  );
  inspector.append(el('h3', 'Earlier commands'));
  const seen = new Set([id]);
  for (const e of snapshot.trace.slice().reverse()) {
    if (seen.has(e.operation_id)) continue;
    seen.add(e.operation_id);
    const b = button(
      e.action + ' / ' + (e.error || e.step) + ' / r' + e.revision,
      () => {
        activeCommand = e.operation_id;
        render();
      },
      'trace-row',
    );
    inspector.append(b);
  }
}
function testPanel() {
  inspector.append(el('h2', 'Test a change'));
  const s = snapshot.state,
    r = s.rows?.find((t) => t.id === selected) ?? s.rows?.at(-1);
  const value = input('test-value', scope === 'home' ? 22 : 50, 'number');
  const expected = input('test-expected', value.value, 'number');
  const output = el('div');
  output.id = 'assertion';
  output.setAttribute('aria-live', 'polite');
  const prior = snapshot.assertion;
  if (prior && (!r || prior.command.payload.slot === r.id)) {
    value.value = prior.command.payload.degrees ?? prior.command.payload.wet;
    expected.value = prior.expected;
  }
  value.oninput = expected.oninput = testPanelRefresh;
  if (r) inspector.append(stat('Selected', s.rows.indexOf(r) + 1 + ' · ' + r.chart.title));
  value.required = expected.required = true;
  value.min = scope === 'home' ? 5 : 0;
  value.max = scope === 'home' ? 32 : 100;
  inspector.append(
    field(scope === 'home' ? 'Target (°C)' : 'Guitar reverb (%)', value),
    field('Expected value', expected),
    action(
      'Run assertion',
      async () => {
        if (!value.reportValidity() || !expected.reportValidity()) return;
        const cmd =
          scope === 'home'
            ? envelope('SetTarget', { degrees: value.valueAsNumber })
            : envelope('SetReverb', { slot: r.id, wet: value.valueAsNumber });
        output.textContent = 'Checking…';
        try {
          const record = await send({
            op: 'assert',
            command: cmd,
            expected: expected.valueAsNumber,
          });
          if (record.operation !== cmd.operation_id) throw Error('No matching test record.');
          snapshot.assertion = record;
        } catch (error) {
          output.textContent = 'Test unavailable. Refresh before retrying.';
          throw error;
        }
        testPanelRefresh();
      },
      'solid',
      scope === 'brunch' && !r,
    ),
    output,
  );
  function testPanelRefresh() {
    const x = snapshot.assertion;
    if (!x) return;
    const current =
      x.revision === snapshot.revision && x.graph === snapshot.graph && x.epoch === snapshot.epoch;
    const same = !r || x.command.payload.slot === r.id;
    const unchanged =
      expected.valueAsNumber === x.expected &&
      value.valueAsNumber === (x.command.payload.degrees ?? x.command.payload.wet);
    const label = !current
      ? 'Earlier revision'
      : !same
        ? 'Other slot'
        : !unchanged
          ? 'Values changed'
          : x.result === 'pass'
            ? 'Passed'
            : 'Failed';
    const details = el('details');
    details.append(
      el('summary', 'Test record'),
      el('code', x.operation),
      stat('Graph', 'r' + x.graph),
      stat('Tick', x.tick),
      stat('Seed', x.seed),
      el('p', x.steps.join(' → ')),
      el('code', x.verified),
      el('code', x.output),
    );
    output.dataset.status = label;
    output.replaceChildren(
      el('strong', label),
      stat('Tested', x.subject),
      stat('Observed', x.actual),
      stat('Expected', x.expected),
      stat('External effects', x.effects),
      stat('Tested revision', 'r' + x.revision),
      details,
    );
  }
  testPanelRefresh();
  if (lastTest) {
    inspector.append(
      el('h3', 'Latest change'),
      stat('Action', lastTest.action),
      stat(
        'Predicted state',
        lastTest.outcome === 'committed'
          ? lastTest.actual === lastTest.expected
            ? 'Matched'
            : 'Mismatch'
          : lastTest.outcome,
      ),
      el('code', lastTest.id),
    );
  }
}
function checkPair(a, b) {
  if (a?.set !== 'Brunch' || b?.set !== a.set || !Number.isSafeInteger(b.revision) ||
      b.revision <= a.revision || b.epoch !== a.epoch || b.manifest === a.manifest ||
      ![a, b].every((show) => Array.isArray(show.rows) && show.rows.length > 0 &&
        show.rows.length <= 128 && new Set(show.rows.map((r) => r.id)).size === show.rows.length &&
        show.rows.every((r) => typeof r.id === 'string' && r.id && r.chart?.title && /^[a-f0-9]{64}$/.test(r.pin))))
    throw Error('Cannot verify the proposed revision.');
}
function revisionPanel(loaded, next) {
  checkPair(loaded, next);
  const panel = el('div', null, 'set-comparison');
  const changes = [];
  const positions = (show) => new Map(show.rows.map((item, i) => [item.id, { item, pos: i + 1 }]));
  const before = positions(loaded), after = positions(next);
  let removed = 0, added = 0;
  for (const id of new Set([...before.keys(), ...after.keys()])) {
    const a = before.get(id), b = after.get(id);
    const title = (a ?? b).item.chart.title;
    const group = el('section');
    group.dataset.occurrence = id;
    const change = (label, left, right) => {
      if (left !== right) group.append(stat(label, left + ' → ' + right));
    };
    let label;
    if (!b) {
      removed++;
      label = 'Removed · ' + a.pos;
      const orphan = ['chart'];
      if (a.item.notes) orphan.push('performer notes');
      if (loaded.mix?.slots[id]) orphan.push('mixer override');
      if (snapshot.state.active?.slot?.id === id) orphan.push('current cue');
      group.append(el('p', 'Orphaned · ' + orphan.join(', '), 'alert'));
    } else if (!a) {
      added++;
      label = 'Added · ' + b.pos;
      group.append(stat('Tempo', b.item.bpm + ' BPM'));
    } else {
      label = 'Slot ' + a.pos;
      change('Position', a.pos, b.pos);
      const x = a.item, y = b.item;
      for (const [key, name] of Object.entries(songLabels)) {
        if (key !== 'notes') change(name, x.chart[key] ?? '—', y.chart[key] ?? '—');
      }
      change('Song', x.song, y.song);
      if (x.pin !== y.pin) {
        group.append(stat('Chart', 'r' + x.chart.revision + ' → r' + y.chart.revision));
        if (x.chart.chordAnchors || y.chart.chordAnchors)
          group.append(sections.summaryLine(y.chart));
        if (x.chart.arrangement || y.chart.arrangement || x.chart.chordAnchors || y.chart.chordAnchors) {
          const parts = el('details');
          parts.append(el('summary', 'Arrangement · ' + sections.summary(y.chart)),
            sections.comparison(x.chart, y.chart, []));
          group.append(parts);
        }
        const pins = el('details');
        pins.append(el('summary', 'Chart fingerprints'), el('code', x.pin), el('code', y.pin));
        group.append(pins);
      }
      change('Tempo', x.bpm, y.bpm);
      change('Guitar reverb', x.guitar + '%', y.guitar + '%');
      change('Vocal reverb', x.vocal + '%', y.vocal + '%');
      change('Reverb source', x.guitarSource, y.guitarSource);
      for (const role of ['guitar', 'singer']) {
        for (const k of noteKeys(role)) {
          change(noteNames[k], noteText(k, x.notes?.[role]?.[k]), noteText(k, y.notes?.[role]?.[k]));
        }
      }
      for (const [line, name] of lines) {
        const mix = (show) => resolveMix(show.mix?.defaults, show.mix?.slots[id], line);
        const l = mix(loaded), r = mix(next);
        const gain = (m) => m.db + ' dB · ' + m.gainSource;
        const mute = (m) => (m.mute ? 'Muted' : 'On') + ' · ' + m.muteSource;
        change(name + ' level', gain(l), gain(r));
        change(name + ' mute', mute(l), mute(r));
      }
    }
    if (!group.childElementCount) continue;
    group.prepend(el('strong', label + ' · ' + title), el('code', id));
    changes.push(group);
  }
  panel.append(
    stat('Loaded → proposed', 'r' + loaded.revision + ' → r' + next.revision),
    el('p', removed + ' removed · ' + added + ' added · ' + (changes.length - removed - added) + ' changed'),
  );
  if (JSON.stringify(loaded.mix?.defaults ?? {}) !== JSON.stringify(next.mix?.defaults ?? {}))
    panel.append(el('p', 'Mixer defaults changed.'));
  panel.append(...changes);
  return panel;
}
function compareRevision() {
  if (!offline && !snapshot.state.lock)
    return propose('Rebase', { loaded: bundle.manifest, incoming: incoming.manifest, sequence: snapshot.state.show_seq });
  $('change').textContent = 'Compare revisions';
  $('diff').replaceChildren(
    el('p', offline ? 'Reconnect to load a revision.' : 'End the rehearsal to change the loaded set.'),
    revisionPanel(bundle, incoming),
  );
  $('actions').replaceChildren(button('Close', () => review.close()));
  review.showModal();
  $('diff').scrollTop = 0;
}
function rehearsal() {
  surface.className = 'perform';
  inspector.replaceChildren(el('h2', 'Brunch'));
  if (!bundle) {
    surface.append(el('h1', 'No pinned show'), el('p', 'Publish the set from Structure.'));
    return;
  }
  preview = load('preview');
  const rows = bundle.rows;
  const active = snapshot.state.active;
  const activeSlot = active?.slot;
  const shown = activeSlot ?? rows[0];
  let role = load('role') || 'Mixer';
  const stale =
    preview &&
    (preview.manifest !== bundle.manifest ||
      preview.rev !== snapshot.revision ||
      preview.sequence !== snapshot.state.show_seq);
  function display() {
    surface.replaceChildren(
      el(
        'p',
        activeSlot ? 'Current / show r' + active.revision : 'Rehearsal / show r' + bundle.revision,
      ),
      el('h1', shown.chart.title),
      el('p', shown.bpm + ' BPM / ' + shown.chart.key),
    );
    stageNotes(shown, role, false);
    if (role === 'Mixer') {
      surface.append(el('p', 'Guitar ' + shown.guitar + '%   /   Vocal ' + shown.vocal + '%'));
      const mix = activeSlot ? active.mix : bundle.mix;
      if (mix)
        for (const [line, label] of lines) {
          const m = resolveMix(mix.defaults, mix.slots[shown.id], line);
          surface.append(
            el('p', label + ' · ' + m.db.toFixed(1) + ' dB · ' + (m.mute ? 'Muted' : 'Unmuted')),
          );
        }
    } else if (role === 'Guitar') {
      if (sections) surface.append(sections.summaryLine(shown.chart));
      surface.append(words(shown.chart));
    }
    else if (shown.chart.arrangement) surface.append(sections.display(shown.chart, false));
    else surface.append(el('p', shown.chart.words.map((w) => w.text).join(' ')));
    if (preview)
      surface.append(
        el(
          'p',
          'Preview / ' + preview.title + ' / ' + preview.bpm + ' BPM' + (stale ? ' / stale' : ''),
        ),
      );
    if (preview && !stale) stageNotes(rows.find((r) => r.id === preview.slot), role, true);
  }
  display();
  $('view').append(
    action('Reconnect', refresh),
    action('Export show', async () => {
      const signed = load('bundle');
      if ((await verify(signed)).manifest !== bundle.manifest)
        throw Error('The loaded set changed. Refresh before exporting.');
      const url = URL.createObjectURL(
        new Blob([JSON.stringify(signed)], { type: 'application/json' }),
      );
      const a = el('a');
      a.href = url;
      a.download = 'brunch-r' + bundle.revision + '.json';
      a.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    }),
  );
  track.append(
    ...['Mixer', 'Guitar', 'Vocal'].map((name) =>
      button(
        name,
        () => {
          role = name;
          store('role', role);
          display();
          for (const b of track.children) b.classList.toggle('active', b.textContent === role);
        },
        name === role ? 'active' : '',
      ),
    ),
  );
  inspector.append(
    stat('Verified show', 'r' + bundle.revision),
    stat('Controller sequence', snapshot.state.show_seq),
  );
  const lock = snapshot.state.lock;
  if (snapshot.revisionReview || incoming || lock || candidateError) {
    inspector.append(stat('Rehearsal', lock === 'live' ? 'Live · silent' : lock === 'armed' ? 'Armed · silent' : 'Maintenance'));
    if (candidateError) inspector.append(el('p', 'Cannot verify the proposed revision. The loaded show is unchanged.', 'alert'));
    if (incoming) inspector.append(
      stat('Proposed show', 'r' + incoming.revision),
      action(lock || offline ? 'Compare revision' : 'Review revision', compareRevision, 'solid'),
    );
    if (!offline) inspector.append(action(lock ? 'End rehearsal' : 'Arm rehearsal', () =>
      propose('SetArmed', { manifest: bundle.manifest, sequence: snapshot.state.show_seq, armed: !lock })));
  }
  const cueControls = [];
  rows.forEach((r, i) => {
    const b = button(
      'Preview ' + (i + 1) + ' / ' + r.chart.title,
      () => {
        store('preview', {
          slot: r.id,
          title: r.chart.title,
          bpm: r.bpm,
          sequence: snapshot.state.show_seq,
          rev: snapshot.revision,
          preview: bundle.revision,
          manifest: bundle.manifest,
        });
        render();
      },
      r.id === preview?.slot ? 'active' : '',
    );
    b.dataset.slot = r.id;
    cueControls.push(b);
    inspector.append(b);
  });
  if (preview) {
    const song = rows.find((r) => r.id === preview.slot);
    if (stale || !song) inspector.append(el('p', 'Stale preview. Choose a song again.', 'alert'));
    else inspector.append(stat('Guitar', song.guitar + '%'), stat('Vocal', song.vocal + '%'));
    const advance = action('Advance', async () => {
      const { slot, manifest, sequence } = preview;
      const cmd = envelope('Cue', { slot, manifest, sequence, preview: preview.preview });
      cmd.expected_revision = preview.rev;
      // A confirmed cue consumes its preview. Never let a new selection
      // replace that preview while the response is still in flight.
      for (const b of cueControls) b.disabled = true;
      say('Advancing to ' + preview.title + '…');
      try {
        await commit(cmd);
      } finally {
        // A refresh replaces the controls. A transport error may keep them.
        for (const b of cueControls) if (b.isConnected) b.disabled = false;
      }
    }, 'solid', offline);
    cueControls.push(advance);
    inspector.append(advance);
  }
  inspector.append(
    el('code', 'SHA-256 ' + bundle.manifest),
    el('small', 'Local rehearsal. No audio output.'),
    action('Private notes', async () => {
      const show = await verify(load('bundle'));
      if (show.manifest !== bundle.manifest || (activeSlot &&
          (active.manifest !== show.manifest || !show.rows.some(r => r.id === shown.id))))
        throw Error('Reconnect to the loaded show before opening private notes.');
      const notes = await import('./sealed.js');
      await notes.openNotes({ api, authenticated, inputHash, field, select, stat, show,
        role, shown, offline, publisher: load('publicKey') });
    }),
  );
}
$('scope').onchange = (e) => run(() => go('Structure', e.target.value));
document.addEventListener('keydown', (e) => {
  if (
    review.open ||
    $('palette').open ||
    e.metaKey ||
    e.ctrlKey ||
    e.altKey ||
    e.target.matches('input,textarea,select')
  )
    return;
  if (e.key === 'Escape' && inputView) {
    run(() => go('Gig'));
    return;
  }
  if (e.key === 'Escape' && editingSections) {
    editingSections = false;
    selected = 'guitar';
    render();
    return;
  }
  if (e.key === 'Escape' && child) {
    run(() => go('Structure', scope, '', child));
    return;
  }
  if (e.key === ' ' && tab === 'Handler' && !e.target.matches('button')) {
    e.preventDefault();
    palette();
    return;
  }
  if (tab === 'Rehearsal' || !model?.nodes.length) return;
  const rows = model.nodes;
  let i = rows.findIndex((n) => n.id === selected);
  if (e.key === 'j' || e.key === 'l') i++;
  else if (e.key === 'k' || e.key === 'h') i--;
  else if (/^[1-9]$/.test(e.key)) i = Number(e.key) - 1;
  else if (e.key === 'Enter' && !e.target.matches('button')) {
    enter(selected);
    return;
  } else return;
  e.preventDefault();
  pick(rows[(i + rows.length) % rows.length]?.id);
});
if ('serviceWorker' in navigator)
  navigator.serviceWorker.register('/sw.js').catch(() => say('Offline shell unavailable.', true));
window.addEventListener('online', () => {
  if (offline) say('Online. Reconnect to check the controller revision.');
});
window.addEventListener('offline', () => {
  if (tab === 'Rehearsal') run(refresh);
});
const [root, view, sub] = location.hash.slice(1).split('/').map(decodeURIComponent);
run(() =>
  go(tabs.includes(view) ? view : 'Structure', root === 'home' ? 'home' : 'brunch', sub || ''),
);
