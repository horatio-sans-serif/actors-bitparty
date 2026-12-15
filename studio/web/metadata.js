// Loaded only on an editor that advertises versioned chart metadata.
export function edit(
  state,
  song,
  labels,
  { inspector, el, field, input, action, stat, propose, inspect },
) {
  const chart = state.charts[song];
  const values = { ...chart, notes: state.studioNotes?.[song] };
  const positions = state.rows.flatMap((r, i) => (r.song === song ? [i + 1] : []));
  const form = el('form', null, 'song-fields');
  const controls = new Map();
  for (const [key, label] of Object.entries(labels)) {
    const id = 'song-' + key;
    let control;
    if (key === 'notes') {
      control = el('textarea');
      control.id = id;
      control.rows = 3;
      control.value = values.notes ?? '';
    } else {
      const numeric = key === 'year' || key === 'bpm';
      control = input(id, values[key] ?? '', numeric ? 'number' : 'text');
      if (numeric) {
        control.min = key === 'year' ? 1000 : 20;
        control.max = key === 'year' ? 9999 : 400;
      }
    }
    if (key === 'key') {
      control.pattern = '[A-G][#b♯♭]?(m| major| minor)?';
      control.title = 'Try G, Dm, F♯ or B♭ minor';
    }
    control.required = ['title', 'key', 'bpm'].includes(key);
    control.autocomplete = 'off';
    controls.set(key, control);
    form.append(field(label, control));
  }
  const submit = action(
    'Review song',
    () => {
      if (!form.reportValidity()) return;
      const patch = {};
      for (const [key, control] of controls) {
        const value = control.value.trim();
        if (control.required && !value) throw Error(labels[key] + ' is required.');
        const next = !value ? null : control.type === 'number' ? control.valueAsNumber : value;
        if (next !== (values[key] ?? null)) patch[key] = next;
      }
      if (!Object.keys(patch).length) throw Error('Change a song field before review.');
      return propose('EditMetadata', { song, revision: chart.revision, patch });
    },
    'solid',
  );
  form.onsubmit = (event) => {
    event.preventDefault();
    submit.click();
  };
  form.onkeydown = (e) => {
    if (e.key === 'Enter' && e.target.tagName === 'INPUT') {
      e.preventDefault();
      submit.click();
    }
  };
  inspector.replaceChildren(
    action('Back to chart', inspect),
    el('h2', 'Shared song'),
    stat('Set positions', positions.join(', ')),
    stat('Chart revision', 'r' + chart.revision),
    form,
    el('small', 'Use sample data. Only Studio editors see these notes.'),
    submit,
  );
  controls.get('title').focus({ preventScroll: true });
  inspector.scrollIntoView({ block: 'start' });
}
