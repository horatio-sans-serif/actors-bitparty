// The owner service supplies this synthetic catalog. Send only stable references,
// role tags, venue type and the explicit request to keep a copy.
const current = (s) => s.venues.find((v) => v.id === s.schedule?.venue);
const lookup = (s, id) => s.directory?.people?.[id];
const label = (p) =>
  p ? p.name + (p.email ? ' · ' + p.email.split('@')[1].split('.')[0] : '') : 'Unknown';
const copies = (s) => s.directory?.history || [];

export function extend(model, s) {
  const contact = lookup(s, current(s)?.contact);
  const n = Object.keys(s.directory?.people || {}).length;
  model.nodes.push(
    {
      id: 'people',
      label: 'People',
      name: contact?.name || 'No main contact',
      detail: n + (n === 1 ? ' person' : ' people'),
    },
    {
      id: 'history',
      label: 'Venue history',
      name: copies(s).length + ' saved',
      detail: copies(s).at(-1)?.venue.name || 'Private copies',
    },
  );
  model.edges.push(['venue', 'people', false], ['venue', 'history', false]);
  return model;
}

function profile(out, v, p, { stat }) {
  out.append(
    stat('Type', v.type),
    stat('Address', v.address),
    stat('Zone', v.zone),
    stat('Hours', v.hours),
    stat('Website', v.website),
    stat('Venue notes', v.notes),
    stat('Main contact', label(p)),
  );
  if (p) details(out, p, stat);
}
function details(out, p, stat) {
  for (const [k, title] of [
    ['email', 'Email'],
    ['phone', 'Phone'],
    ['notes', 'Person notes'],
  ])
    if (p[k]) out.append(stat(title, p[k]));
  if (p.roles) out.append(stat('Roles', p.roles.join(', ')));
}

export function review(before, after, cmd, ui) {
  const { el, stat } = ui;
  const out = el('div', null, 'gig-preview');
  const v = current(after);
  if (cmd.action === 'SavePerson') {
    const p = lookup(after, cmd.payload.id);
    const prior = lookup(before, p.id);
    out.append(stat('Person', p.name));
    if (prior) out.append(stat('Previous roles', prior.roles.join(', ')));
    details(out, p, stat);
    out.append(el('small', 'These roles grant no permissions. Contact details stay off stage.'));
  } else if (cmd.action === 'SaveVenue') {
    const prev = current(before);
    out.append(stat('Venue', v.name));
    if (prev.type !== v.type) out.append(stat('Previous type', prev.type));
    if (prev.contact !== v.contact)
      out.append(stat('Previous contact', label(lookup(before, prev.contact))));
    profile(out, v, lookup(after, v.contact), ui);
    out.append(el('small', 'Saved copies and the loaded set stay unchanged.'));
  } else if (cmd.action === 'RememberVenue') {
    const copy = copies(after).at(-1);
    if (!copy || copy.id !== cmd.operation_id) throw Error('Missing venue copy.');
    out.append(
      el('small', 'This local copy keeps the contact details even after you change or clear them.'),
      stat('Venue', copy.venue.name + ' · r' + copy.revision),
      stat('Start', ui.display(copy.schedule.startMs, copy.venue.zone)),
      stat('End', ui.display(copy.schedule.endMs, copy.venue.zone)),
    );
    profile(out, copy.venue, copy.contact, ui);
  } else throw Error('Unknown directory change.');
  return out;
}

export function inspect(s, selected, catalog, ui) {
  const { el, stat, field, select, input, inspector: out, action, pick, propose, display } = ui;
  const v = current(s);
  const note = el('small', 'Owner · Synthetic data only', 'directory-note');
  if (selected === 'people') {
    out.append(el('h2', 'People'), note);
    const chosen = select(
      'person-id',
      catalog.people.map((p) => [p.id, label(p)]),
      v?.contact,
    );
    const body = el('div', null, 'directory-form');
    out.append(field('Sample person', chosen), body);
    function draw() {
      const saved = lookup(s, chosen.value);
      const p = catalog.people.find((p) => p.id === chosen.value);
      body.replaceChildren();
      details(body, p, stat);
      const tags = input('person-roles', saved?.roles.join(', ') || '');
      tags.placeholder = 'Singer, Tour Manager';
      tags.autocomplete = 'off';
      const suggestions = select('person-preset', [
        ['', 'Choose a role'],
        ...catalog.roles.map((r) => [r, r]),
      ]);
      const save = action(
        'Review person',
        () => propose('SavePerson', { id: p.id, roles: read() }),
        'solid',
      );
      const error = el('small');
      error.setAttribute('aria-live', 'polite');
      const read = () => tags.value.split(',').map((t) => t.trim().replace(/\s+/gu, ' '));
      function validate() {
        const roles = read();
        const bad =
          roles.length > 24 ||
          roles.some(
            (t) => !/^[-\p{L} &/]+$/u.test(t) || !/\p{L}/u.test(t) || Array.from(t).length > 40,
          );
        const repeated = new Set(roles.map((t) => t.toLowerCase())).size !== roles.length;
        error.textContent = bad
          ? 'Use 1 to 24 roles, up to 40 letters each.'
          : repeated
            ? 'Remove the duplicate role.'
            : 'Role tags grant no permissions.';
        save.disabled = bad || repeated;
      }
      suggestions.onchange = () => {
        if (suggestions.value)
          tags.value = [...read().filter(Boolean), suggestions.value].join(', ');
        suggestions.value = '';
        validate();
      };
      tags.oninput = validate;
      body.append(
        field('Add a role', suggestions),
        field('Roles and custom tags, comma separated', tags),
        error,
        save,
        action('Back to venue', () => pick('venue')),
      );
      validate();
    }
    chosen.onchange = draw;
    draw();
    return;
  }
  if (selected === 'history') {
    out.append(el('h2', 'Venue history'), note);
    const history = copies(s);
    if (!catalog.retention)
      out.append(el('small', 'Saving a copy requires venue history permission.'));
    else if (!v?.address) out.append(el('small', 'Save the current venue before keeping a copy.'));
    else
      out.append(
        action(
          'Review new copy',
          () => propose('RememberVenue', { venue: v.id, confirm: true }),
          'solid',
        ),
      );
    if (history.length) {
      const picker = select(
        'venue-copy',
        [...history].reverse().map((c) => [c.id, c.venue.name + ' · r' + c.revision]),
      );
      const box = el('div', null, 'directory-form');
      function show() {
        const c = history.find((h) => h.id === picker.value);
        box.replaceChildren(
          stat('Start', display(c.schedule.startMs, c.venue.zone)),
          stat('End', display(c.schedule.endMs, c.venue.zone)),
        );
        profile(box, c.venue, c.contact, ui);
      }
      picker.onchange = show;
      show();
      out.append(field('Saved copy', picker), box);
    } else out.append(stat('Saved copies', 'None'));
    out.append(action('Back to venue', () => pick('venue')));
    return;
  }
  out.append(el('h2', v?.name || 'Venue'), note);
  if (v) {
    const type = select(
      'venue-type',
      catalog.types.map((t) => [t, t]),
      v.type,
    );
    const contact = select(
      'venue-contact',
      [['', 'Unknown'], ...Object.values(s.directory?.people || {}).map((p) => [p.id, label(p)])],
      v.contact || '',
    );
    const profile = catalog.profiles[v.id];
    out.append(
      field('Type', type),
      field('Main contact', contact),
      action('Edit people', () => pick('people')),
      stat('Address', profile.address),
      stat('Zone', v.zone),
      stat('Hours', profile.hours),
      stat('Website', profile.website),
      stat('Notes', profile.notes),
      action(
        'Review venue',
        () =>
          propose('SaveVenue', { venue: v.id, type: type.value, contact: contact.value || null }),
        'solid',
      ),
      action('Venue history', () => pick('history')),
    );
  } else
    out.append(
      el('small', 'Choose a venue in the schedule.'),
      action('Edit people', () => pick('people')),
    );
  out.append(action('Edit schedule', () => pick('schedule')));
}
