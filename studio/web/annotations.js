// Only the live owner view sees this data. Never read it from a stage row.
import { el } from './scene.js';
const key = (t) => t.kind + '/' + t.id;
const names = { set: 'Set', slot: 'Occurrence', song: 'Song', field: 'Song field', section: 'Section', part: 'Part', line: 'Line', word: 'Word' };

function anchors(state, song, labels) {
  const targets = new Map();
  const add = (kind, id, title) => targets.set(key({kind,id}), {kind, id, title});
  if (song == null) {
    add('set', 'set', 'Brunch');
    state.rows.forEach((r, i) => add('slot', r.id, (i+1) + ' · ' + r.chart.title));
    return targets;
  }
  const chart = state.charts[song], graph = chart.arrangement;
  add('song', song, chart.title);
  for (const [id, name] of Object.entries(labels)) add('field', id, name);
  const words = new Map(chart.words.map(w => [w.id, w.text]));
  if (!graph) {
    chart.words.forEach((word, i) => add('word', word.id, (i+1) + ' · ' + word.text));
    return targets;
  }
  for (const visit of graph.order) {
    if (targets.has('section/' + visit.section)) continue;
    const s = graph.sections.find(s => s.id === visit.section);
    const positions = graph.order.flatMap((v, i) => v.section === s.id ? [i+1] : []);
    const title = positions.join(', ') + ' · ' + (s.name || s.kind);
    add('section', s.id, title);
    s.parts.forEach((part, i) => {
      const label = title + ' · ' + (i+1) + ' ' + part.tag;
      add('part', part.id, label);
      part.lines.forEach((line, j) => {
        const pos = positions.join(', ') + ' · part ' + (i+1) + ' · line ' + (j+1);
        add('line', line.id, pos + ' · ' + line.words.map(w => words.get(w)).join(' ').slice(0,48));
        line.words.forEach((id,k) => add('word',id,words.get(id) + ' · ' + pos + ' · word ' + (k+1)));
      });
    });
  }
  return targets;
}

export function changes(before, after, labels) {
  const result = el('div', null, 'score-review');
  const lookup = (state) => {
    const charts = new Map();
    return new Map((state.studioAnnotations || []).map(a => {
      if (!charts.has(a.song)) charts.set(a.song, anchors(state, a.song, labels));
      const point = charts.get(a.song).get(key(a.target));
      const name = (point ? names[point.kind] + ' · ' + point.title : 'Needs a new target');
      return [a.id, {name, item:a, missing:!point}];
    }));
  };
  const old = lookup(before), next = lookup(after);
  const describe = (label, value) => {
    const a = value.item;
    result.append(el('h4', label + ' · ' + a.kind + ' ' + a.order),
      el('small', value.name), el('p', a.text));
  };
  for (const id of new Set([...old.keys(), ...next.keys()])) {
    const a = old.get(id), b = next.get(id);
    if (a && b && a.missing === b.missing && JSON.stringify(a.item) === JSON.stringify(b.item)
        && (a.item.target.kind !== 'slot' || a.name === b.name)) continue;
    if (a) describe(b ? 'Before' : 'Remove', a);
    if (b) describe(a ? 'After' : 'Add', b);
  }
  if (result.childElementCount) result.prepend(el('h3', 'Studio only'));
  return result;
}

export function edit(state, song, labels, {inspector, field, input, select, action, row, inspect, propose}, slot) {
  const set = song == null;
  const chart = state.charts[song], all = anchors(state, song, labels);
  const notes = (state.studioAnnotations || []).filter(a => a.song === song);
  const missing = notes.filter(a => !all.has(key(a.target)));
  const saved = select('annotation-item', [['', 'New annotation'], ...notes.map(a =>
    [a.id, (missing.includes(a) ? 'Repair' : all.get(key(a.target)).title) + ' · ' + a.order + ' · ' + a.text])], slot ? '' : missing[0]?.id);
  const panel = el('div',null,'section-fields');
  const send = change => set ? propose('EditSetAnnotation', {change})
    : propose('EditAnnotation', {song, revision:chart.revision, change});
  function render() {
    const current = notes.find(a => a.id === saved.value);
    const existing = current && all.get(key(current.target));
    const kinds = new Set([...all.values()].map(p => p.kind));
    const category = select('annotation-category', [...kinds].map(k => [k,names[k]]),
      existing?.kind ?? (kinds.has(current?.target.kind) ? current.target.kind : set ? (slot ? 'slot' : 'set') : 'song'));
    const target = select('annotation-target', []);
    function choose(initial) {
      target.replaceChildren(new Option('Choose a target', ''));
      for (const p of all.values()) if (p.kind === category.value)
        target.add(new Option(p.title, p.id));
      target.value = initial || '';
      if (!current && target.options.length === 2) target.selectedIndex=1;
    }
    choose(current ? existing?.id : slot);
    category.onchange = () => choose();
    const kind = select('annotation-kind', [['note','Note'], ['cue','Cue']],current?.kind);
    const order = input('annotation-order', current?.order ?? Math.min(999,(notes.at(-1)?.order ?? 0)+1),'number');
    order.min=1; order.max=999; order.required=true;
    const text = el('textarea');
    text.id='annotation-text'; text.rows=3; text.autocomplete='off'; text.value=current?.text || '';
    panel.replaceChildren();
    if (current && !existing) panel.append(el('p', 'The original target is gone. Choose a new one or remove the annotation.', 'alert'));
    panel.append(field('Attach to',category), field('Target',target),
      row(field('Type',kind),field('Display order',order)),field('Text',text),
      action('Review annotation', () => {
        if (!target.value) throw Error('Choose a target first.');
        if (!order.reportValidity()) return;
        const value=text.value.trim();
        if (!value || new TextEncoder().encode(value).length>360 || /[\r\n]/.test(value))
          throw Error('Use one line of text up to 360 bytes.');
        return send({op:'Save',id:current?.id ?? null,kind:kind.value,scope:'studio',
          order:order.valueAsNumber,text:value,target:{kind:category.value,id:target.value}});
      },'solid'));
    if (current) panel.append(action('Remove annotation', () => send({op:'Remove',id:current.id})));
  }
  saved.onchange=render;
  inspector.replaceChildren(el('h2',set ? 'Brunch' : chart.title),el('small','Studio only · Visible to local editors. Kept off stage.'),
    field('Annotations',saved),panel,action(set ? 'Back to set' : 'Back to chart',inspect));
  render();
  inspector.parentElement.scrollTop=0;
}
