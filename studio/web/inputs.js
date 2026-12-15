// The directory is private. Soundcheck reads a separate signed projection of
// the two routes, bound to this gig revision and the locally trusted show.
const assignments = (s) => s.directory?.assignments || {};
const channels = (line) => line.channels.join(' + ');
const path = (line) => line.device + ' · ' + channels(line);
const name = (p) => p.name + (p.email ? ' · ' + p.email.split('@')[1].split('.')[0] : '');
const describe = (a) => (a ? a.line.label + ' · ' + path(a.line) : 'Unassigned');

export function model(s, catalog) {
  const bindings = assignments(s);
  const count = Object.keys(bindings).length;
  const lines = catalog.lines.map((spec) => {
    const a = bindings[spec.id];
    return {
      id: spec.id,
      label: 'Strip ' + spec.strip + ' · ' + spec.source,
      name: a?.line.label || spec.labels[0],
      detail: a ? 'Device ' + path(a.line) : 'Unassigned',
    };
  });
  return {
    layout: 'tree',
    nodes: [
      {
        id: 'desk',
        label: 'Soundcheck',
        name: 'Mixer inputs',
        detail: count + ' of ' + lines.length + ' assigned',
      },
      ...lines,
    ],
    edges: lines.map((l) => [l.id, 'desk', !!bindings[l.id]]),
  };
}

export function review(before, after, cmd, { el, stat }) {
  const key = cmd.payload.line;
  const prior = assignments(before)[key];
  const next = assignments(after)[key];
  const panel = el('div', null, 'gig-preview');
  if (prior)
    panel.append(
      stat('Previous', describe(prior)),
      stat('Previous performer', name(before.directory.people[prior.person]) + ' · ' + prior.role),
    );
  if (next) {
    const line = next.line;
    panel.append(
      stat('Mixer strip ' + line.strip, line.label),
      stat('Performer', name(after.directory.people[next.person])),
      stat('Role', next.role),
      stat('Interface', line.interface),
      stat(line.channels.length === 2 ? 'Stereo pair' : 'Mono channel', channels(line)),
      stat('Signal', line.source + ' → Dry → Mixer'),
      stat('Monitor', line.monitor === 'meter' ? 'Meter only' : 'Off'),
    );
  } else if (prior) panel.append(stat('Strip ' + prior.line.strip, 'Clear assignment'));
  else throw Error('Missing assignment.');
  panel.append(
    el('small', 'This changes the simulated soundcheck. The loaded show and cue stay unchanged.'),
  );
  return panel;
}

async function checked(snapshot, ui) {
  const { api, verify, authenticated, inputHash } = ui;
  const record = await api('/v1/gigs/brunch/soundcheck');
  const body = await authenticated(record);
  const show = await verify(await api('/v1/gigs/brunch/bundle'));
  const routes = snapshot.catalog.inputs.lines.map((l) => assignments(snapshot.state)[l.id]?.line);
  const expected = {
    schema: 'bandplan.soundcheck/1',
    setManifest: show.manifest,
    setRevision: show.revision,
    gigRevision: snapshot.revision,
    epoch: show.epoch,
    rate: 48000,
    frames: 96,
    lines: routes,
  };
  if (
    show.inputs?.profile !== 'brunch.synthetic/1' ||
    (await inputHash(body)) !== (await inputHash(expected))
  )
    throw Error('The soundcheck changed. Refresh the inputs and check again.');
  const reading = await api('/v1/gigs/brunch/soundcheck/readings');
  const devices = [...new Set(body.lines.map((l) => l.device))];
  if (reading.manifest !== record.manifest || Object.keys(reading.trials).length !== devices.length)
    throw Error('The measurement belongs to another plan. Refresh and check again.');
  for (const d of devices) {
    const rows = reading.trials[d];
    if (rows?.length !== 6) throw Error('Missing soundcheck samples.');
    for (const [i, row] of rows.entries()) {
      const affected = body.lines
        .filter((l) => l.device === d && (i === 2 || i === 3))
        .map((l) => l.id);
      if (
        JSON.stringify(row.absent) !== JSON.stringify(affected) ||
        ![row.left, row.right].every((v) => Number.isFinite(v) && Math.abs(v) <= 1)
      )
        throw Error('The measured channels did not recover as expected.');
    }
  }
  return { plan: body, trials: reading.trials, devices };
}
function level(v) {
  return v === 0 ? 'Silent' : (20 * Math.log10(Math.abs(v))).toFixed(1) + ' dBFS';
}

function desk(snapshot, ui) {
  const { el, inspector: out, action, pick, stat } = ui;
  const lines = snapshot.catalog.inputs.lines;
  const current = assignments(snapshot.state);
  const status = el('div', null, 'directory-form');
  status.setAttribute('aria-live', 'polite');
  out.append(
    el('h2', 'Mixer inputs'),
    el('small', 'Simulated · No audio output', 'directory-note'),
  );
  for (const spec of lines) {
    const a = current[spec.id];
    out.append(
      action('Strip ' + spec.strip + ' · ' + (a?.line.label || spec.labels[0]), () =>
        pick(spec.id),
      ),
      stat('Input', a ? 'Device ' + path(a.line) : 'Unassigned'),
    );
  }
  if (lines.every((l) => current[l.id])) {
    out.append(
      action(
        'Check signed inputs',
        async () => {
          status.replaceChildren();
          const { plan, trials, devices } = await checked(snapshot, ui);
          function render(device, index) {
            const block = trials[device][index];
            status.replaceChildren(
              stat('Verified', 'Gig r' + plan.gigRevision + ' · Set r' + plan.setRevision),
              el(
                'h3',
                index === 2
                  ? 'Device ' + device + ' disconnected'
                  : index === 5
                    ? 'Device ' + device + ' restored'
                    : 'Native mixer test',
              ),
            );
            for (const route of plan.lines) {
              const row = stat(
                route.label,
                block.absent.includes(route.id) ? 'Missing' : 'Connected',
              );
              row.dataset.strip = route.id;
              status.append(row);
            }
            const output = el('div', null, 'input-meter');
            output.id = 'input-reading';
            for (const side of ['left', 'right']) {
              const meter = el('meter');
              meter.min = 0;
              meter.max = 1;
              meter.value = Math.abs(block[side]);
              meter.setAttribute('aria-label', side + ' level');
              output.append(stat(side === 'left' ? 'Left' : 'Right', level(block[side])), meter);
            }
            status.append(
              output,
              el(
                'small',
                index === 5
                  ? 'Two valid blocks received. The input faded back in.'
                  : 'Generated signal · 48 kHz · 96 frames per block',
              ),
            );
            if (index === 2) status.append(action('Reconnect ' + device, () => render(device, 5)));
            else
              for (const id of devices)
                status.append(action('Disconnect ' + id, () => render(id, 2)));
          }
          render(devices[0], 1);
        },
        'solid',
      ),
      status,
    );
  } else out.append(el('small', 'Assign both lines and publish a show to verify the plan.'));
  out.append(action('Edit people', ui.people));
}

export function inspect(snapshot, selected, ui) {
  const { el, select, field, action, inspector: out, propose, pick } = ui;
  if (selected === 'desk') return desk(snapshot, ui);
  const s = snapshot.state;
  const catalog = snapshot.catalog.inputs;
  const spec = catalog.lines.find((l) => l.id === selected);
  const saved = assignments(s)[selected];
  const other = Object.values(assignments(s)).find((a) => a.line.id !== selected);
  const people = Object.values(s.directory?.people || {}).filter((p) =>
    p.roles.some((r) => spec.roles.includes(r)),
  );
  out.append(
    el('h2', 'Strip ' + spec.strip + ' · ' + spec.labels[0]),
    el('small', 'Simulated · ' + spec.source + ' → Dry → Mixer', 'directory-note'),
  );
  if (!people.length) {
    out.append(
      el('p', 'Save a person with the role ' + spec.roles.join(' or ') + '.'),
      action('Edit people', ui.people, 'solid'),
      action('Mixer inputs', () => pick('desk')),
    );
    return;
  }
  const player = select(
    'input-person',
    people.map((p) => [p.id, name(p)]),
    saved?.person,
  );
  const role = select('input-role', []);
  const device = select(
    'input-device',
    catalog.devices.map((d) => [d, 'Device ' + d + ' · 4 inputs']),
    saved?.line.device,
  );
  const label = select(
    'input-label',
    spec.labels.map((n) => [n, n]),
    saved?.line.label,
  );
  const width = select(
    'input-width',
    [
      ['1', 'Mono'],
      ['2', 'Stereo'],
    ],
    saved?.line.channels.length,
  );
  const first = select('input-channel', []);
  const monitor = select(
    'input-monitor',
    [
      ['off', 'Off'],
      ['meter', 'Meter only'],
    ],
    saved?.line.monitor,
  );
  const warning = el('small');
  warning.setAttribute('aria-live', 'polite');
  function payload() {
    return {
      line: selected,
      person: player.value,
      role: role.value,
      device: device.value,
      label: label.value,
      width: Number(width.value),
      channel: Number(first.value),
      monitor: monitor.value,
    };
  }
  const save = action('Review input', () => propose('BindLine', payload()), 'solid');
  function validate() {
    const p = payload();
    const shared = other?.person === p.person;
    const same = other?.line.device === p.device;
    let problem = '';
    if (shared && !same) problem = 'Use device ' + other.line.device + ' for this performer.';
    else if (!shared && same) problem = 'This device belongs to the other performer.';
    else if (same && other.line.channels.some((n) => n >= p.channel && n < p.channel + p.width))
      problem = 'Channel in use by ' + other.line.label + '.';
    warning.textContent = problem;
    warning.hidden = !problem;
    warning.className = 'alert';
    save.disabled = !!problem;
  }
  function refreshChannels(preferred) {
    first.replaceChildren();
    for (let n = 1; n <= catalog.channels - Number(width.value) + 1; n++)
      first.add(new Option(width.value === '2' ? n + ' + ' + (n + 1) : String(n), String(n)));
    if (preferred && preferred <= first.options.length) first.value = String(preferred);
    validate();
  }
  function refreshRoles(initial) {
    const roles = people
      .find((p) => p.id === player.value)
      .roles.filter((r) => spec.roles.includes(r));
    role.replaceChildren(...roles.map((r) => new Option(r, r)));
    if (roles.includes(initial)) role.value = initial;
    if (other && (!saved || player.value !== saved.person))
      device.value =
        other.person === player.value
          ? other.line.device
          : catalog.devices.find((d) => d !== other.line.device);
    validate();
  }
  width.onchange = () => refreshChannels(Number(first.value));
  first.onchange = device.onchange = validate;
  player.onchange = () => refreshRoles();
  refreshRoles(saved?.role);
  refreshChannels(saved?.line.channels[0]);
  out.append(
    field('Performer', player),
    field('Role', role),
    field('Mixer label', label),
    field('Interface', device),
    field('Format', width),
    field('Channels', first),
    field('Monitor', monitor),
    warning,
    save,
  );
  if (saved) out.append(action('Review clear', () => propose('ClearLine', { line: selected })));
  out.append(action('Mixer inputs', () => pick('desk')));
}
