// Local calendar fields are interpreted in the venue's zone, never the Mac's.
// The actor receives integer instants and independently checks the venue and duration.
const minute = 60000;
const formatters = new Map();
const two = (n) => String(n).padStart(2, '0');
function local(ms, zone) {
  if (!formatters.has(zone)) {
    formatters.set(
      zone,
      new Intl.DateTimeFormat('en-CA', {
        timeZone: zone,
        hourCycle: 'h23',
        year: 'numeric',
        month: '2-digit',
        day: '2-digit',
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
      }),
    );
  }
  const p = Object.fromEntries(
    formatters
      .get(zone)
      .formatToParts(ms)
      .map(({ type, value }) => [type, value]),
  );
  return (
    p.year.padStart(4, '0') +
    '-' +
    p.month +
    '-' +
    p.day +
    'T' +
    p.hour +
    ':' +
    p.minute +
    ':' +
    p.second
  );
}
const wallMs = (s) => Date.parse(s + 'Z');
function offset(ms, zone) {
  const minutes = (wallMs(local(ms, zone)) - ms) / minute;
  const n = Math.abs(minutes);
  return 'UTC' + (minutes < 0 ? '−' : '+') + two(Math.floor(n / 60)) + ':' + two(n % 60);
}
export function display(ms, zone) {
  if (ms == null) return 'Not recorded';
  return local(ms, zone).slice(0, 16).replace('T', ' ') + ' · ' + offset(ms, zone);
}
function instants(value, zone) {
  // Each fixture zone has at most one transition in this three-day window.
  // Round-trip both candidate offsets. A gap yields no matches, a fold yields two.
  if (!/^\d{4}-\d\d-\d\dT\d\d:\d\d$/.test(value)) return [];
  const t = wallMs(value);
  if (!Number.isFinite(t)) return [];
  const choices = new Set();
  for (const h of [-36, 0, 36]) {
    const sample = t + h * 60 * minute;
    const ms = t - (wallMs(local(sample, zone)) - sample);
    if (Number.isFinite(ms) && ms % minute === 0 && local(ms, zone) === value + ':00')
      choices.add(ms);
  }
  return [...choices].sort((a, b) => a - b);
}
function short(ms, zone) {
  return ms == null ? '—' : local(ms, zone).slice(11, 16);
}
const venueOf = (s) => s.venues.find((v) => v.id === s.schedule?.venue);
const entry = (s, actual) => {
  const t = actual ? s.actual : s.schedule;
  if (t?.startMs == null && t?.endMs == null) return actual ? 'Not recorded' : 'Not scheduled';
  return short(t.startMs, s.schedule.zone) + ' → ' + short(t.endMs, s.schedule.zone);
};
export function model(s) {
  const venue = venueOf(s);
  const plan = s.schedule;
  function detail(t) {
    const date = (ms) => local(ms, plan.zone).slice(0, 10);
    if (t.startMs == null || t.endMs == null) return date(t.startMs ?? t.endMs);
    const elapsed = (t.endMs - t.startMs) / minute;
    if (date(t.startMs) !== date(t.endMs)) return date(t.startMs) + ' → ' + date(t.endMs);
    if (offset(t.startMs, plan.zone) !== offset(t.endMs, plan.zone))
      return elapsed + ' min · Clock change';
    return date(t.startMs) + ' · ' + elapsed + ' min';
  }
  return {
    nodes: [
      {
        id: 'venue',
        label: 'Venue',
        name: venue?.name || 'Not selected',
        detail: venue?.zone || 'Brunch',
      },
      {
        id: 'schedule',
        label: 'Scheduled',
        name: entry(s, false),
        detail: plan ? detail(plan) : 'Set a start time',
      },
      {
        id: 'actual',
        label: 'Actual',
        name: entry(s, true),
        detail:
          s.actual.endMs != null || s.actual.startMs != null
            ? detail(s.actual)
            : 'Record start or end',
      },
    ],
    layout: 'tree',
    edges: [
      ['venue', 'schedule', false],
      ['venue', 'actual', false],
    ],
  };
}
export function review(before, after, actual, { el, stat }) {
  const box = el('div', null, 'gig-preview');
  const a = actual ? before.actual : before.schedule;
  const b = actual ? after.actual : after.schedule;
  const zone = after.schedule.zone;
  const prior = before.schedule?.zone;
  box.append(stat('Venue', venueOf(after).name), stat('Local time', zone));
  if (prior && before.schedule.venue !== after.schedule.venue)
    box.append(stat('Previous venue', venueOf(before).name + ' · ' + prior));
  for (const [field, label] of [
    ['startMs', 'Start'],
    ['endMs', 'End'],
  ]) {
    const old = a?.[field],
      next = b[field];
    if (old != null && (old !== next || prior !== zone))
      box.append(stat('Previous ' + label.toLowerCase(), display(old, prior)));
    box.append(
      stat(label, next == null && old != null ? 'Clear recorded time' : display(next, zone)),
    );
  }
  if (!actual) box.append(stat('Elapsed time', b.durationMinutes + ' min'));
  box.append(
    el(
      'small',
      actual
        ? 'The schedule stays unchanged.'
        : 'Recorded times and the loaded set stay unchanged.',
    ),
  );
  return box;
}

export function inspect(
  s,
  selected,
  { el, field, input, select, stat, action, inspector, propose, pick },
) {
  const plan = s.schedule;
  const venue = venueOf(s);
  if (selected === 'venue') {
    inspector.append(el('h2', venue?.name || 'Venue'));
    if (venue)
      inspector.append(
        stat('Type', venue.type),
        stat('Zone', venue.zone),
        stat('Main contact', 'Unknown'),
      );
    inspector.append(action('Edit schedule', () => pick('schedule'), 'solid'));
    return;
  }
  const actual = selected === 'actual';
  if (actual && !plan) {
    inspector.append(
      el('h2', 'Actual times'),
      el('p', 'Choose a venue and schedule the gig first.'),
      action('Set schedule', () => pick('schedule'), 'solid'),
    );
    return;
  }
  const options = s.venues.map((v) => [v.id, v.name]);
  const place = select('gig-venue', options, venue?.id);
  let zone = (venue || s.venues[0]).zone;
  const zoneText = el('small', zone);
  zoneText.id = 'gig-zone';
  inspector.append(
    el('h2', actual ? 'Actual times' : 'Gig schedule'),
    actual ? stat('Venue', venue.name) : field('Venue', place),
    zoneText,
  );
  const summary = el('div', null, 'gig-result');
  summary.setAttribute('aria-live', 'polite');
  const save = action(
    actual ? 'Review actual times' : 'Review schedule',
    () => {
      const change = readChange();
      return propose(actual ? 'RecordGigTimes' : 'ScheduleGig', change);
    },
    'solid',
  );
  function calendar(id, title, ms) {
    const control = input(id, '', 'datetime-local');
    control.step = '60';
    const box = el('div', null, 'gig-time');
    const fold = select(id + '-fold', []);
    const foldField = field('This time occurs twice', fold);
    box.append(field(title, control), foldField);
    function update(preferred) {
      const matches = instants(control.value, zone);
      foldField.hidden = matches.length !== 2;
      fold.replaceChildren(new Option('Choose an occurrence', ''));
      matches.forEach((t, i) =>
        fold.add(new Option((i ? 'Second' : 'First') + ' · ' + offset(t, zone), String(t))),
      );
      if (matches.includes(preferred)) fold.value = String(preferred);
    }
    function set(t) {
      control.value = t == null ? '' : local(t, zone).slice(0, 16);
      update(t);
    }
    set(ms);
    control.oninput = () => {
      update();
      refresh();
    };
    fold.onchange = refresh;
    function read() {
      if (control.validity.badInput) throw Error('Complete the date and time.');
      if (!control.value && actual) return null;
      if (!control.value) throw Error('Choose a local ' + title.toLowerCase() + '.');
      const choices = instants(control.value, zone);
      if (!choices.length)
        throw Error('This minute does not exist in ' + zone + '. Choose a different time.');
      if (choices.length === 1) return choices[0];
      if (!fold.value || !choices.includes(Number(fold.value)))
        throw Error('Choose the first or second occurrence.');
      return Number(fold.value);
    }
    return { box, read, set };
  }
  const start = calendar(
    'gig-start',
    actual ? 'Actual start' : 'Start',
    actual ? s.actual.startMs : plan?.startMs,
  );
  const end = calendar(
    'gig-end',
    actual ? 'Actual end' : 'End',
    actual ? s.actual.endMs : plan?.endMs,
  );
  const length = input('gig-duration', plan?.durationMinutes ?? 90, 'number');
  length.min = '1';
  const lengthField = field('Duration in minutes', length);
  const mode = select('gig-mode', [
    ['duration', 'Duration'],
    ['end', 'End time'],
  ]);
  const explicit = () => actual || mode.value === 'end';
  inspector.append(start.box);
  if (!actual) inspector.append(field('Set by', mode), lengthField);
  inspector.append(end.box, summary, save);
  if (actual) inspector.append(el('small', 'Leave a time blank to clear it in review.'));
  function readChange() {
    const startMs = start.read();
    let finish, endMs;
    if (explicit()) {
      endMs = end.read();
      if (startMs != null && endMs != null && endMs <= startMs)
        throw Error('End must follow start.');
      if (actual) return { startMs, endMs };
      finish = { endMs };
    } else {
      const n = length.valueAsNumber;
      if (!Number.isSafeInteger(n) || n < 1)
        throw Error('Enter a positive whole number of minutes.');
      finish = { durationMinutes: n };
    }
    return { venue: place.value, zone, startMs, finish };
  }
  function refresh() {
    lengthField.hidden = explicit();
    end.box.hidden = !explicit();
    summary.classList.remove('alert');
    try {
      const change = readChange();
      if (!explicit()) {
        const t = change.startMs + length.valueAsNumber * minute;
        if (!Number.isSafeInteger(t) || t > 253402300740000)
          throw Error('End is outside the calendar.');
        end.set(t);
        summary.replaceChildren(stat('Ends', display(t, zone)));
      } else if (change.startMs != null && (actual ? change.endMs : change.finish.endMs) != null) {
        const n = ((actual ? change.endMs : change.finish.endMs) - change.startMs) / minute;
        length.value = n;
        summary.replaceChildren(stat('Elapsed time', n + ' min'));
      } else {
        summary.replaceChildren();
      }
      save.disabled = false;
    } catch (e) {
      summary.textContent = e.message;
      summary.classList.add('alert');
      save.disabled = true;
    }
  }
  place.onchange = () => {
    // Keep complete instants when changing venue. A partially entered wall
    // clock needs to be resolved again in the new zone.
    const values = [start, end].map((c) => {
      try {
        return c.read();
      } catch {
        return null;
      }
    });
    zone = s.venues.find((v) => v.id === place.value).zone;
    zoneText.textContent = zone;
    start.set(values[0]);
    end.set(values[1]);
    refresh();
  };
  mode.onchange = refresh;
  length.oninput = refresh;
  refresh();
}
