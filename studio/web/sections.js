import { el } from './scene.js';
const kinds = ['intro', 'verse', 'chorus', 'bridge', 'solo', 'outro', 'custom'];
const title = (s) => s[0].toUpperCase() + s.slice(1);
const label = (s) => (s.name ? title(s.kind) + ' · ' + s.name : title(s.kind));
const wordMap = (c) => new Map(c.words.map((w) => [w.id, w.text]));
const items = (xs, n) => Array.isArray(xs) && xs.length > 0 && xs.length <= n;
const exact = (v, keys) =>
  !!v && typeof v === 'object' && !Array.isArray(v) && Object.keys(v).sort().join(' ') === keys;
const clean = (v, n) =>
  typeof v === 'string' &&
  new TextEncoder().encode(v).length <= n &&
  !/[\p{Cc}\u200b-\u200f\u2028-\u202e\u2060-\u2069\ufeff]/u.test(v);
export function valid(c) {
  const a = c.arrangement,
    ids = new Set(),
    used = new Set();
  const unique = (id) =>
    clean(id, 96) && /^[a-zA-Z0-9.-]+$/.test(id) && !ids.has(id) && ids.add(id);
  if (
    !exact(a, 'order sections') ||
    !items(a.order, 32) ||
    !items(a.sections, 32) ||
    !Array.isArray(c.words) ||
    c.words.length > 256 ||
    !c.words.every(
      (w) => exact(w, 'id text') && unique(w.id) && clean(w.text, 80) && w.text.trim(),
    ) ||
    !c.chords ||
    Array.isArray(c.chords) ||
    typeof c.chords !== 'object'
  )
    return false;
  const words = wordMap(c),
    sections = new Set();
  for (const s of a.sections) {
    if (
      !exact(s, 'id kind name parts') ||
      !unique(s.id) ||
      !kinds.includes(s.kind) ||
      !clean(s.name, 48) ||
      s.name.trim() !== s.name ||
      (s.kind === 'custom' && !s.name) ||
      !items(s.parts, 16)
    )
      return false;
    sections.add(s.id);
    for (const p of s.parts) {
      if (
        !exact(p, 'cues id lines tag') ||
        !unique(p.id) ||
        !Array.isArray(p.lines) ||
        !Array.isArray(p.cues)
      )
        return false;
      if (p.tag === 'lyrics') {
        if (!items(p.lines, 32) || p.cues.length) return false;
        for (const l of p.lines) {
          if (
            !exact(l, 'gaps id words') ||
            !unique(l.id) ||
            !items(l.words, 256) ||
            !Array.isArray(l.gaps) ||
            l.gaps.length !== l.words.length + 1 ||
            !l.gaps.every((g) => clean(g, 80) && !/[\p{Alphabetic}\p{N}\u0300-\u036f]/u.test(g))
          )
            return false;
          for (const w of l.words) {
            if (!words.has(w) || used.has(w)) return false;
            used.add(w);
          }
        }
      } else if (p.tag === 'instrumental') {
        if (!items(p.cues, 32) || p.lines.length) return false;
        let last = 0;
        for (const q of p.cues) {
          const pos = q.bar * 32 + q.beat;
          if (
            !exact(q, 'bar beat chord id text') ||
            !unique(q.id) ||
            !Number.isInteger(q.bar) ||
            q.bar < 1 ||
            q.bar > 999 ||
            !Number.isInteger(q.beat) ||
            q.beat < 1 ||
            q.beat > 32 ||
            pos <= last ||
            !clean(q.text, 96) ||
            !clean(q.chord, 16) ||
            q.text !== q.text.trim() ||
            q.chord !== q.chord.trim() ||
            !(q.text || q.chord)
          )
            return false;
          last = pos;
        }
      } else return false;
    }
  }
  return (
    used.size === words.size &&
    Object.entries(c.chords).every(([id, v]) => used.has(id) && clean(v, 16) && v.length) &&
    a.order.every((v) => exact(v, 'id section') && unique(v.id) && sections.has(v.section)) &&
    new Set(a.order.map((v) => v.section)).size === sections.size
  );
}
function visits(c) {
  const a = c.arrangement;
  const sections = new Map(a.sections.map((s) => [s.id, s]));
  return a.order.map((v, i) => ({
    ...v,
    index: i + 1,
    definition: sections.get(v.section),
    count: a.order.filter((x) => x.section === v.section).length,
  }));
}
function lineText(l, words, chords = {}) {
  return l.words.reduce(
    (s, id, i) => s + (chords[id] ? '[' + chords[id] + ']' : '') + words.get(id) + l.gaps[i + 1],
    l.gaps[0],
  );
}
const cueText = (q) =>
  'Bar ' +
  q.bar +
  ' · Beat ' +
  q.beat +
  (q.chord ? ' · ' + q.chord : '') +
  (q.text ? ' · ' + q.text : '');
export function display(chart, guitar = true, only = null) {
  const body = el('div', null, 'score');
  const words = wordMap(chart);
  for (const v of visits(chart)) {
    if (only && only !== v.id) continue;
    const box = el('section');
    box.dataset.visit = v.id;
    box.append(el('h4', v.index + ' · ' + label(v.definition)));
    for (const p of v.definition.parts) {
      for (const line of p.lines) {
        const item = el('div', null, 'lyric');
        item.dataset.line = line.id;
        item.append(line.gaps[0]);
        for (const [i, id] of line.words.entries()) {
          const span = el('span', words.get(id));
          span.dataset.word = id;
          if (guitar && chart.chords[id]) span.dataset.chord = chart.chords[id];
          item.append(span, line.gaps[i + 1]);
        }
        box.append(item);
      }
      for (const cue of p.cues) box.append(el('div', cueText(guitar ? cue : { ...cue, chord: '' }), 'bar-cue'));
    }
    body.append(box);
  }
  return body;
}
export function summary(chart) {
  if (!chart.arrangement) return 'Single line';
  return visits(chart)
    .map((v) => label(v.definition))
    .join(' → ');
}
export function model(chart) {
  const rows = visits(chart);
  return {
    nodes: rows.map((v) => ({
      id: v.id,
      label: 'Section ' + v.index,
      name: label(v.definition),
      detail:
        (v.count > 1 ? 'Shared × ' + v.count : 'Independent') +
        ' · ' +
        v.definition.parts.length +
        (v.definition.parts.length === 1 ? ' part' : ' parts'),
    })),
    edges: rows.slice(1).map((v, i) => [rows[i].id, v.id, false]),
  };
}
export function comparison(old, next, orphans) {
  const group = el('div', null, 'song-changes');
  for (const [name, c] of [
    ['Before', old],
    ['After', next],
  ]) {
    const detail = el('div', null, 'score-review');
    detail.append(el('strong', name + ' · r' + c.revision));
    if (!c.arrangement)
      detail.append(
        el(
          'p',
          c.words.map((w) => (c.chords[w.id] ? '[' + c.chords[w.id] + ']' : '') + w.text).join(' '),
        ),
      );
    else {
      const words = wordMap(c);
      for (const v of visits(c)) {
        detail.append(
          el(
            'h4',
            v.index +
              ' · ' +
              label(v.definition) +
              (v.count > 1 ? ' · Shared × ' + v.count : ' · Independent'),
          ),
        );
        for (const p of v.definition.parts) {
          for (const l of p.lines) detail.append(el('p', lineText(l, words, c.chords)));
          for (const q of p.cues) detail.append(el('p', cueText(q)));
        }
      }
    }
    group.append(detail);
  }
  if (orphans.length)
    group.prepend(
      el('p', 'Reattach before publishing · ' + orphans.map((o) => o.chord).join(', '), 'alert'),
    );
  return group;
}

const choices = new Map();
export function inspect(state, r, selected, ui) {
  const { inspector: box, action, field, input, select, stat, row, propose, close } = ui;
  const chart = r.chart,
    song = r.song,
    revision = chart.revision;
  const visit = selected,
    a = chart.arrangement;
  const v = a && visits(chart).find((v) => v.id === visit);
  const so = v?.definition;
  const send = (op, params = {}) =>
    propose('EditSection', { song, revision, change: { op, ...params } });
  const menu = (key, entries, initial) => {
    const name = visit + '/' + key;
    const s = select(key, entries, choices.get(name) ?? initial);
    if (s.selectedIndex < 0) s.selectedIndex = 0;
    s.onchange = () => {
      choices.set(name, s.value);
      redraw();
    };
    return s;
  };
  function redraw() {
    box.replaceChildren();
    inspect(state, r, selected, ui);
  }
  const controls = (items, id, kind, params = {}) => {
    const i = items.findIndex((x) => x.id === id);
    const move = (before) => send('Move' + kind, { visit, ...params, before });
    const name = (kind || 'section').toLowerCase();
    return row(
      action('Earlier', () => move(items[i - 1].id), '', i === 0),
      action('Later', () => move(items[i + 2]?.id ?? null), '', i === items.length - 1),
      action(
        'Remove ' + name,
        () => send('Remove' + kind, { visit, ...params }),
        '',
        items.length === 1,
      ),
    );
  };
  box.append(action('Back to chart', close), el('h2', v ? label(so) : 'Song sections'));
  if (v) {
    box.append(stat('Position', v.index + ' of ' + a.order.length), display(chart, true, visit));
    if (v.count > 1)
      box.append(
        el(
          'small',
          'Edits affect positions ' +
            visits(chart)
              .filter((x) => x.section === v.section)
              .map((x) => x.index)
              .join(', ') +
            '.',
        ),
        action('Make independent', () => send('Detach', { visit })),
      );
  }
  const modes = v ? ['Section', 'Lines and cues', 'Parts', 'New section'] : ['Start'];
  const mode = menu(
    'section-mode',
    modes.map((t) => [t, t]),
    'Section',
  );
  if (v) box.append(field('Edit', mode));
  if (!v || ['Section', 'New section'].includes(mode.value)) {
    const rename = v && mode.value === 'Section';
    if (rename) {
      box.append(
        row(
          action('Repeat shared', () => send('Repeat', { visit, mode: 'shared' })),
          action('Repeat copy', () => send('Repeat', { visit, mode: 'copy' })),
        ),
        controls(a.order, visit, ''),
      );
    }
    const kind = select(
      'section-kind',
      kinds.map((k) => [k, title(k)]),
      rename ? so.kind : v ? 'chorus' : 'verse',
    );
    const name = input('section-name', rename ? so.name : '');
    box.append(field('Type', kind), field('Name · optional except for Custom', name));
    const header = () => ({ kind: kind.value, name: name.value.trim() });
    if (rename) box.append(action('Review name', () => send('Rename', { visit, ...header() })));
    else if (!v && chart.words.length) {
      box.append(
        el('p', chart.words.map((w) => w.text).join(' ')),
        action('Use current line', () => send('Start', header()), 'solid'),
      );
    } else
      content('Add section', (payload) => send('AddSection', { ...header(), content: payload }));
    return;
  }
  function cueFields(parent, q = {}) {
    const bar = input('section-bar', q.bar ?? 1, 'number'),
      beat = input('section-beat', q.beat ?? 1, 'number');
    const text = input('cue-text', q.text ?? ''),
      chord = input('cue-chord', q.chord ?? '');
    bar.min = beat.min = 1;
    bar.max = 999;
    beat.max = 32;
    parent.append(
      row(field('Bar', bar), field('Beat', beat)),
      field('Cue', text),
      field('Cue chord', chord),
    );
    return () => ({
      bar: bar.valueAsNumber,
      beat: beat.valueAsNumber,
      text: text.value.trim(),
      chord: chord.value.trim(),
    });
  }
  function content(label, save) {
    const tag = select('part-type', [
      ['Lyrics', 'Lyrics'],
      ['Instrumental', 'Instrumental'],
    ]);
    const fields = el('div', null, 'section-fields');
    const text = input('first-line', '');
    function update() {
      fields.replaceChildren();
      let payload;
      if (tag.value === 'Lyrics') {
        fields.append(field('First line', text));
        payload = () => ({ type: 'Lyrics', text: text.value });
      } else {
        const read = cueFields(fields);
        payload = () => ({ type: 'Instrumental', ...read() });
      }
      fields.append(action(label, () => save(payload()), 'solid'));
    }
    tag.onchange = update;
    update();
    box.append(field('New part', tag), fields);
  }
  const options = so.parts.map((p, i) => [p.id, i + 1 + ' · ' + title(p.tag)]);
  const part = menu('part-id', options);
  const p = so.parts.find((x) => x.id === part.value);
  box.append(field('Part', part));
  if (mode.value === 'Parts') {
    box.append(controls(so.parts, p.id, 'Part', { part: p.id }));
    content('Add part', (content) => send('AddPart', { visit, content }));
    return;
  }
  if (p.tag === 'instrumental') {
    const cue = menu('cue-id', [...p.cues.map((q) => [q.id, cueText(q)]), ['', 'New cue']]);
    const q = p.cues.find((x) => x.id === cue.value);
    box.append(field('Bar and beat', cue));
    const read = cueFields(box, q);
    const where = { visit, part: p.id, cue: q?.id ?? null };
    box.append(
      action(q ? 'Review cue' : 'Add cue', () => send('SaveCue', { ...where, ...read() }), 'solid'),
    );
    if (q)
      box.append(action('Remove cue', () => send('RemoveCue', where), '', p.cues.length === 1));
    return;
  }
  const words = wordMap(chart);
  const lines = menu(
    'line-id',
    p.lines.map((l, i) => [l.id, i + 1 + ' · ' + lineText(l, words)]),
  );
  const line = p.lines.find((l) => l.id === lines.value),
    base = { visit, line: line.id };
  const target = menu(
    'token-id',
    line.words.map((w, i) => [w, i + 1 + ' · ' + words.get(w)]),
    line.words.find((w) => chart.chords[w]),
  );
  const word = target.value,
    index = line.words.indexOf(word);
  const text = input('token-text', words.get(word)),
    left = input('token-left', line.gaps[index]),
    right = input('token-right', line.gaps[index + 1]);
  const chord = input('token-chord', chart.chords[word] ?? '');
  box.append(field('Line', lines), field('Word', target));
  for (const o of state.orphans.filter((o) => o.song === song)) {
    box.append(
      el('small', 'Missing anchor · ' + o.chord, 'alert'),
      action(
        'Reattach ' + o.chord,
        () => propose('AttachChord', { song, word, orphan: o.id, chord: o.chord }),
        '',
        !!chart.chords[word],
      ),
    );
  }
  box.append(
    field('Text', text),
    row(field('Before word', left), field('After word', right)),
    action(
      'Review word',
      () =>
        send('SetWord', { ...base, word, text: text.value, left: left.value, right: right.value }),
      'solid',
    ),
    field('Chord', chord),
    action('Attach chord', () => propose('AttachChord', { song, word, chord: chord.value.trim() })),
  );
  const add = input('insert-token', ''),
    extra = input('new-line', '');
  const insert = (after) => send('InsertWord', { ...base, after, text: add.value });
  box.append(
    field('New word', add),
    row(
      action('Insert before', () => insert(line.words[index - 1] ?? null)),
      action('Insert after', () => insert(word)),
    ),
    action('Delete word', () => send('RemoveWord', { ...base, word }), '', line.words.length === 1),
    el('h3', 'Lines'),
    controls(p.lines, line.id, 'Line', { part: p.id, line: line.id }),
    field('New lyric line', extra),
    action('Add line', () => send('AddLine', { visit, part: p.id, text: extra.value })),
  );
}
