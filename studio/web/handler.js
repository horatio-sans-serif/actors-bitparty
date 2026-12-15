// Editor projections only. The actor owns type checking, ordering and execution.
import { el } from './scene.js';
const values = new Map();
const inputs = { Input: [], Branch: ['Value', 'Condition'], Join: ['Yes', 'No'] };
const outputs = { Return: [], Compare: ['Value', 'Condition'], Branch: ['Yes', 'No'] };
const labels = { Value: 'Number', Condition: 'Boolean', Yes: 'Yes · number', No: 'No · number' };
const links = (net) => [
  ...Object.entries(net.edges).map(([source, target]) =>
    ({ source, target, output: 'Value', input: 'Value' })),
  ...(net.links || []),
];
const kindNames = ['Input','Compare','Branch','Double','Increment','Validate','Join','Return'];
const pinName = (net, id, pin) => net.nodes[id] + ' · ' + labels[pin];
const title = (net, id) => net.nodes[id] + ' / ' + id.slice(0, 6);
const threshold = (net, id) => net.thresholds?.[id] ?? 10;

// Position by dependency depth, independently of the instruction order.
// Carry branch lane hints through longer paths. Never execute a diagram in JS.
function layout(net, execution, fault) {
  const wires = links(net);
  const seen = new Map((execution?.path || []).map((visit, i) => [visit.id, { ...visit, index: i + 1 }]));
  const incoming = new Map(Object.keys(net.nodes).map(id => [id, []]));
  for (const wire of wires) incoming.get(wire.target).push(wire);
  const positions = new Map();
  function place(id) {
    if (positions.has(id)) return positions.get(id);
    const parents = incoming.get(id);
    const column = Math.max(0, ...parents.map(w => place(w.source).column + 1));
    const lane = parents.map(w => {
      const sign = w.output === 'Yes' ? -1 : w.output === 'No' ? 1 : 0;
      return place(w.source).lane + sign / (column || 1);
    }).reduce((a, b) => a + b, 0) / (parents.length || 1);
    const position = { id, column, lane };
    positions.set(id, position);
    return position;
  }
  const order = Object.keys(net.nodes).map(place).sort((a, b) =>
    a.column - b.column || a.lane - b.lane ||
    kindNames.indexOf(net.nodes[a.id]) - kindNames.indexOf(net.nodes[b.id]));
  const nodes = order.map(({ id, column }, i) => {
    const peers = order.filter(n => n.column === column);
    const lane = peers.findIndex(n => n.id === id) - (peers.length - 1) / 2;
    const name = net.nodes[id], visit = seen.get(id);
    const hint = { Compare: '≥ ' + threshold(net, id), Branch: 'Yes / No', Join: 'Yes / No',
      Validate: '0 – 100', Double: '× 2', Increment: '+ 1', Input: 'Number', Return: 'Result' };
    const failed = fault?.id === id;
    const active = visit?.arm ? visit.arm + ' · ' : '';
    const annotation = visit && name === 'Compare' ?
      visit.value + (visit.value >= threshold(net, id) ? ' ≥ ' : ' < ') + threshold(net, id) :
      visit ? active + visit.value : hint[name];
    return {
      id, name, column, lane, failed, reached: !!visit,
      label: failed ? 'Stopped' : visit ? 'Step ' + visit.index :
        execution ? 'Skipped' : 'Node ' + (i + 1),
      detail: failed ? fault.code : annotation,
    };
  });
  const edges = wires.map(w => {
    const a = seen.get(w.source), b = seen.get(w.target);
    const passes = !!(a && b && (net.nodes[w.source] !== 'Branch' || w.output === a.arm) &&
      (net.nodes[w.target] !== 'Join' || w.input === b.arm));
    return [w.source, w.target, passes, w.output, w.input];
  });
  return { nodes, edges, layout: 'handler' };
}

export function create(snapshot, ui) {
  const { action, field, input, select, row, stat, inspector, send, envelope, propose,
          say, redraw, inputHash } = ui;
  const s = snapshot.state, scope = snapshot.scope;
  const same = JSON.stringify(s.draft) === JSON.stringify(s.published);
  let published = false, test = null, fault = null;
  const graph = () => published ? s.published : s.draft;
  const trace = () => fault ? null : !published && test ? test.execution :
    published || same ? s.execution : null;
  const model = () => layout(graph(), trace(), fault);
  const choose = (next) => { published = next; fault = null; redraw(); };

  function tools(view, palette) {
    if (!published) view.append(action('Add actor', palette, 'solid'));
    if (s.published) {
      const toggle = action(published ? 'Edit draft' : 'View r' + s.revision, () => choose(!published));
      toggle.id = 'handler-toggle';
      view.append(toggle);
    }
  }
  function integer(id, raw) {
    const value = input(id, raw, 'number');
    value.required = true;
    value.step = 1;
    value.min = -2147483648;
    value.max = 2147483647;
    return value;
  }
  function wiring(net, selected) {
    const nodes = model().nodes, wires = links(net);
    if (!nodes.length) return;
    const choices = nodes.map(({id,name},i) => [id, (i+1) + '  ' + name]);
    const from = select('from', choices, selected);
    const to = select('to', choices, choices.find(([id]) => id !== selected)?.[0]);
    const out = select('out-port', []), into = select('in-port', []);
    const chosen = () => ({ source: from.value, output: out.value, target: to.value, input: into.value });
    const connect = action('Connect', () => propose('Connect', chosen()), 'solid');
    const disconnect = action('Disconnect', () =>
      propose('Disconnect', { source: from.value, output: out.value }));
    const status = el('small');
    status.id = 'wire-status';
    function update() {
      const w = wires.find(w => w.source === from.value && w.output === out.value);
      connect.disabled = !out.value || !into.value;
      disconnect.disabled = !w;
      status.textContent = w ? 'Wired to ' + pinName(net, w.target, w.input) :
        !out.value ? 'Return has no output.' : !into.value ? 'Input has no receiving port.' : 'Open output';
    }
    function ports(node, control, specs) {
      const names = specs[net.nodes[node.value]] ?? ['Value'];
      control.replaceChildren(...names.map(name => new Option(labels[name], name)));
      control.disabled = !names.length;
      update();
    }
    from.onchange = () => ports(from, out, outputs);
    to.onchange = () => ports(to, into, inputs);
    out.onchange = into.onchange = update;
    from.onchange();
    to.onchange();
    inspector.append(row(field('From', from), field('Output', out)),
      row(field('To', to), field('Input', into)), status, row(connect, disconnect));
  }
  function explain(error, live) {
    const source = error.data?.fault;
    if (source && (live ? s.published : s.draft)?.nodes[source.id]) {
      fault = source;
      test = null;
      published = live;
      redraw(source.id);
    }
    throw error;
  }
  async function verify(cmd, prediction) {
    if (prediction.status !== 'tested' || prediction.effects !== 0 ||
        prediction.basedOn !== snapshot.revision || prediction.input !== await inputHash(cmd) ||
        prediction.digest !== await inputHash(prediction.state))
      throw Error('The handler preview changed. Refresh before applying.');
  }
  function panel(selected) {
    const net = graph(), kind = net.nodes[selected], path = trace();
    inspector.append(el('h2', published ? 'Published r' + s.revision : 'Draft handler'));
    if (!published) inspector.append(stat('Published', s.revision ?
      'r' + s.revision + (same ? '' : ' · Draft differs') : 'None'));
    const current = integer('run-value', values.get(scope) ?? s.execution?.input ?? 5);
    current.oninput = () => values.set(scope, current.value);
    const controls = row();
    if (!published) controls.append(action('Test draft', async () => {
      if (!current.reportValidity()) return;
      const command = envelope('TestHandler', { input: current.valueAsNumber, mapped: true });
      try {
        const result = await send({op:'test', command});
        await verify(command, result);
        test = result.state;
        fault = null;
        redraw();
        say('Draft tested. Nothing saved.');
      } catch (e) { explain(e, false); }
    }, 'solid', !kind));
    controls.append(action('Run published', async () => {
      if (!current.reportValidity()) return;
      try { await propose('RunHandler', { input: current.valueAsNumber }); }
      catch (e) { explain(e, true); }
    }, published ? 'solid' : '', !s.revision));
    const result = el('div', null, 'handler-outcome');
    result.id = 'result';
    if (!published && test) result.append(el('strong','Draft result ' + test.result));
    result.append(el('span', s.result == null ? 'No saved result' : 'Saved result ' + s.result + ' · r' + s.revision));
    if (fault) result.append(el('strong', net.nodes[fault.id] + ' · ' + fault.code, 'error'));
    inspector.append(field('Value', current), controls, result);
    if (!published) {
      inspector.append(row(
        action('Undo', () => propose('Undo'), '', !s.undo.length),
        action('Publish handler', () => propose('PublishHandler', {mapped:true}), '', !kind)));
    }
    if (!kind) return;
    const header = el('h3', kind);
    header.id = 'source-node';
    header.dataset.source = selected;
    inspector.append(header);
    if (kind === 'Compare') {
      const n = integer('threshold', threshold(net, selected));
      n.disabled = published;
      inspector.append(field('Yes when value is at least', n));
      if (!published) inspector.append(action('Set threshold', () => {
        if (n.reportValidity()) return propose('SetThreshold', {id:selected, value:n.valueAsNumber});
      }));
    }
    if (!published) wiring(net, selected);
    if (path || published) {
      const steps = el('details');
      steps.id = 'path';
      steps.open = published;
      steps.append(el('summary', 'Execution path'));
      for (const v of path?.path || []) {
        const b = action(net.nodes[v.id] + (v.arm ? ' · ' + v.arm : '') + '  →  ' + v.value, () => redraw(v.id));
        b.dataset.step = v.id;
        steps.append(b);
      }
      if (!path) steps.append(el('p','No recorded path yet.'));
      inspector.append(steps);
    }
    const source = el('details');
    source.id = 'source-map';
    source.append(el('summary','Node and connections'), el('code', selected));
    if (path) source.append(el('small','Program hash'),el('code',path.graph));
    const pc = published || same ? s.program?.findIndex(op => op.id === selected) : -1;
    if (pc >= 0) source.append(stat('Instruction', pc + 1));
    for (const w of links(net)) {
      if (w.source === selected) source.append(stat(labels[w.output] + ' →', title(net,w.target)));
      if (w.target === selected) source.append(stat('→ ' + labels[w.input], title(net,w.source)));
    }
    inspector.append(source);
    if (!published) inspector.append(action('Remove', () => propose('RemoveActor', {id:selected})));
  }
  function preview(cmd, next, diff) {
    const p = cmd.payload;
    const rows = {
      Connect: () => [stat('From',pinName(s.draft,p.source,p.output)),
        stat('To',pinName(s.draft,p.target,p.input))],
      Disconnect: () => [stat('Disconnect',pinName(s.draft,p.source,p.output))],
      RemoveActor: () => [stat('Remove',title(s.draft,p.id))],
      SetThreshold: () => [stat('Yes at or above',threshold(s.draft,p.id) + ' → ' + p.value)],
      PublishHandler: () => [stat('New version','r' + next.revision),
        stat('Instructions',next.program.length), el('small','The new version starts without a saved result.')],
      RunHandler: () => [stat('Version', 'r' + s.revision), stat('Input',p.input),
        stat('Expected result',next.result), el('p', next.execution?.path.map(
          step => s.published.nodes[step.id] + (step.arm ? ' (' + step.arm + ')' : '')).join(' → '))],
      Undo: () => [stat('Nodes',Object.keys(next.draft.nodes).length),stat('Wires',links(next.draft).length)],
    }[cmd.action];
    if (rows) diff.firstChild.replaceWith(...rows());
  }
  return { model, tools, panel, preview, verify, kinds:kindNames, editing:() => !published };
}
