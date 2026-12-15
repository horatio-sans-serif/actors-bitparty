// This document imports the renderer only. It never initializes an editable workspace.
import { scene, el, button } from './scene.js';
const $ = (id) => document.getElementById(id);
const inspector = $('inspect');
const value = (x, suffix = '') => (x == null ? '—' : String(x) + suffix);
const hash = async (obj) =>
  Array.from(
    new Uint8Array(
      await crypto.subtle.digest('SHA-256', new TextEncoder().encode(JSON.stringify(obj))),
    ),
    (v) => v.toString(16).padStart(2, '0'),
  ).join('');
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

async function openEvent() {
  const match = /^#(brunch\/set|home\/room)\/([1-9][0-9]{0,15})\/([a-f0-9]{64})$/.exec(
    location.hash,
  );
  if (!match) throw Error();
  const [, route, id, pin] = match;
  const [scope, target] = route.split('/');
  const response = await fetch(
    '/v1/workspaces/' + scope + '/actors/' + target + '/history/' + id + '/' + pin,
    { headers: { 'X-Studio': '1' }, cache: 'no-store', redirect: 'error' },
  );
  if (!response.ok) throw Error();
  const pair = await response.json();
  const { pin: token, ...event } = pair.event;
  if (
    pair.scope !== scope ||
    pair.target !== target ||
    pair.effects !== 0 ||
    event.step !== 'committed' ||
    !Number.isSafeInteger(event.cursor) ||
    String(event.cursor) !== id ||
    token !== pin ||
    (await hash([scope, target, event])) !== pin ||
    (await hash(pair.before)) !== event.before_hash ||
    (await hash(pair.after)) !== event.after_hash
  )
    throw Error();
  return pair;
}
function compare(pair) {
  const { scope, event, before, after } = pair;
  const previous = event.revision - 1;
  const music = scope === 'brunch';
  const title = music ? 'Brunch' : 'Studio thermostat';
  const revisions = ['r' + previous, 'r' + event.revision];
  const displayAction = event.action.replace(/([a-z])([A-Z])/g, '$1 $2');
  const keys = Array.from(new Set([...Object.keys(before), ...Object.keys(after)])).filter(
    (k) => !same(before[k], after[k]),
  );
  const changedSlots = music
    ? [...new Set([...after.rows, ...before.rows].map((r) => r.id))].filter((id) => {
        const locate = (s) => s.rows.findIndex((r) => r.id === id);
        const a = locate(before),
          b = locate(after);
        return (
          a !== b || !same(before.rows[a], after.rows[b]) || !same(before.slots[a], after.slots[b])
        );
      })
    : [];
  const song = (id) => [...after.rows, ...before.rows].find((r) => r.id === id).chart.title;
  $('root').textContent = title;
  document.title = title + ' / ' + displayAction + ' / ' + revisions[1] + ' | GOATWAND';
  $('action').textContent = displayAction;
  $('live').href = '/#' + scope + '/Trace';
  $('live').textContent = 'Open current trace';
  $('revision').textContent = 'Event ' + event.cursor;
  $('track').append(el('span', 'Operation'), el('code', event.operation_id));
  $('status').textContent = 'Recorded on this Mac. No external effects.';
  let current = 'edit',
    list = false,
    camera;
  const mood = (state) => (state.heat ? 'Heating' : 'Idle');
  const nodes = [
    { id: 'edit', label: title, name: displayAction, detail: 'Event ' + event.cursor },
    ...[before, after].map((state, i) => ({
      id: i ? 'after' : 'before',
      label: i ? 'After' : 'Before',
      name: 'Revision ' + (previous + i),
      detail: music ? state.rows.length + ' songs' : state.target + ' °C · ' + mood(state),
    })),
  ];
  const model = {
    layout: 'tree',
    nodes,
    edges: [
      ['edit', 'before', false],
      ['edit', 'after', false],
    ],
  };
  function inspect(id) {
    current = id;
    camera.mark(id);
    inspector.replaceChildren();
    const properties = el('table');
    const row = (k, a, b, heading = false) => {
      const tr = el('tr');
      tr.append(el('th', k));
      if (id !== 'after') tr.append(el(heading ? 'th' : 'td', a));
      if (id !== 'before') tr.append(el(heading ? 'th' : 'td', b));
      if (!heading && a !== b && id === 'edit') tr.className = 'changed';
      properties.append(tr);
    };
    const caption = el(
      'h2',
      music ? (changedSlots.length ? song(changedSlots[0]) : 'Show') : 'Thermostat',
    );
    inspector.append(caption);
    const draw = (slot) => {
      properties.replaceChildren();
      row('Revision', ...revisions, true);
      const line = (name, f) => row(name, f(before), f(after));
      if (!music) {
        line('Target', (s) => value(s.target, ' °C'));
        line('Room', (s) => value(s.room, ' °C'));
        line('Mode', mood);
      } else if (slot) {
        caption.textContent = song(slot);
        const find = (s) => s.rows.find((r) => r.id === slot);
        line('Position', (s) => value(s.rows.indexOf(find(s)) + 1 || null));
        line('Guitar reverb', (s) => value(find(s)?.guitar, '%'));
        line('Vocal reverb', (s) => value(find(s)?.vocal, '%'));
        line('Tempo', (s) => value(find(s)?.bpm, ' BPM'));
        line('Chart', (s) => value(find(s)?.chart.revision));
        for (const part of ['guitar', 'vocal']) {
          const settings = (s) => s.slots.find((r) => r.id === slot)?.mix?.['brunch.' + part];
          if (!same(settings(before), settings(after))) {
            const label = part === 'guitar' ? 'Guitar' : 'Vocal';
            line(label + ' gain', (s) =>
              settings(s)?.gainTenthsDb == null ? 'Inherit' : settings(s).gainTenthsDb / 10 + ' dB',
            );
            line(label + ' mute', (s) =>
              settings(s)?.mute == null ? 'Inherit' : settings(s).mute ? 'On' : 'Off',
            );
          }
        }
        $('slot').textContent = slot;
      } else {
        line('Songs', (s) => s.rows.length);
        line('Published', (s) => value(s.published?.body?.revision));
        line('Cue', (s) => value(s.show_seq));
      }
    };
    if (changedSlots.length > 1) {
      const choice = el('select');
      choice.setAttribute('aria-label', 'Changed occurrence');
      for (const slot of changedSlots) {
        const pos = after.rows.findIndex((r) => r.id === slot);
        const option = el('option', (pos === -1 ? 'Removed' : pos + 1) + ' · ' + song(slot));
        option.value = slot;
        choice.append(option);
      }
      choice.onchange = () => draw(choice.value);
      inspector.append(choice);
    }
    inspector.append(properties);
    if (changedSlots.length) {
      const code = el('code');
      code.id = 'slot';
      inspector.append(el('small', 'Occurrence'), code);
    }
    draw(changedSlots[0]);
    inspector.append(el('h3', 'Recorded fields'));
    if (!keys.length) inspector.append(el('span', 'No state change'));
    for (const k of keys) {
      const more = el('details');
      more.append(el('summary', k));
      more.ontoggle = () => {
        if (!more.open || more.children.length > 1) return;
        for (const side of ['before', 'after']) {
          if (id !== 'edit' && side !== id) continue;
          more.append(
            el('strong', side === 'before' ? 'Before' : 'After'),
            el('pre', JSON.stringify(pair[side][k], null, 2) ?? 'Absent'),
          );
        }
      };
      inspector.append(more);
    }
  }
  function render() {
    camera?.dispose();
    $('view').replaceChildren(
      button(list ? 'Scene' : 'List', () => {
        list = !list;
        render();
      }),
    );
    if (!list) $('view').append(button('Fit', () => camera.fit()));
    camera = scene($('surface'), model, current, inspect, inspect, scope + '/history', list);
    inspect(current);
  }
  render();
  document.addEventListener('keydown', (e) => {
    if (e.defaultPrevented || e.altKey || e.metaKey || e.ctrlKey || e.target.closest('select'))
      return;
    if (!['j', 'k', 'h', 'l'].includes(e.key)) return;
    e.preventDefault();
    const i = nodes.findIndex((n) => n.id === current);
    inspect(nodes[(i + (['j', 'l'].includes(e.key) ? 1 : 2)) % 3].id);
    $('surface').querySelector('.selected').focus();
  });
}
window.addEventListener('hashchange', () => location.reload());
openEvent()
  .then(compare)
  .catch(() => {
    $('workspace').hidden = true;
    document.body.classList.add('unavailable');
    $('surface').replaceChildren();
    $('view').replaceChildren();
    $('inspect').replaceChildren(
      el('h2', 'Change unavailable'),
      el('p', 'Check the link and reconnect to the original Studio workspace.'),
    );
    $('action').textContent = 'History unavailable';
    $('status').textContent = 'No verified change to display.';
    $('track').replaceChildren();
    $('revision').textContent = '';
  });
