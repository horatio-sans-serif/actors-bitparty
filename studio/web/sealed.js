// Private messages have their own Bitparty actor. Only the enrolled player
// decrypts them. Keep the ordinary show, controller and export paths untouched.
import { el, button } from './scene.js';

const cryptoAPI = crypto.subtle;
const utf8 = (s) => new TextEncoder().encode(s);
const encoded = (a) => utf8(JSON.stringify(a));
const hex = (bytes) =>
  Array.from(new Uint8Array(bytes), (b) => b.toString(16).padStart(2, '0')).join('');
const until = (g) => g.issued + 4 * 3600000;
const ensure = (ok) => {
  if (!ok) throw Error('Invalid private message');
};
function bytes(str, size) {
  ensure(typeof str === 'string' && str.length === size * 2 && /^[0-9a-f]+$/.test(str));
  return new Uint8Array(str.match(/../g).map((x) => parseInt(x, 16)));
}
const sign = async (device, value) =>
  hex(await cryptoAPI.sign('Ed25519', device.signer, encoded(value)));
const validLine = (text) =>
  text &&
  text.trim() === text &&
  utf8(text).length <= 256 &&
  !/[\u0000-\u001f\u007f-\u009f\u200b-\u200f\u2028-\u202e\u2060-\u2069\ufeff]/u.test(text);
const oaep = { name: 'RSA-OAEP', hash: 'SHA-256' };
async function wrappingKey(value) {
  const key = await cryptoAPI.importKey('spki', bytes(value, 422), oaep, false, ['encrypt']);
  ensure(key.algorithm.modulusLength === 3072 && hex(key.algorithm.publicExponent) === '010001');
  return key;
}

// The keys never leave the profile. Save the private CryptoKey handles using
// structured clone. Only public enrolment data can be copied to the operator.
async function newDevice(role) {
  const auth = await cryptoAPI.generateKey('Ed25519', false, ['sign', 'verify']);
  const verify = hex(await cryptoAPI.exportKey('raw', auth.publicKey));
  if (role === 'Owner') return { role, verify, signer: auth.privateKey };
  const pair = await cryptoAPI.generateKey(
    { ...oaep, modulusLength: 3072, publicExponent: new Uint8Array([1, 0, 1]) },
    false,
    ['encrypt', 'decrypt'],
  );
  return {
    role,
    verify,
    signer: auth.privateKey,
    opener: pair.privateKey,
    encryption: hex(await cryptoAPI.exportKey('spki', pair.publicKey)),
  };
}
function dbCall(method, id, value) {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open('brunch.private/1', 1);
    request.onupgradeneeded = () => request.result.createObjectStore('local');
    request.onerror = () => reject(request.error);
    request.onsuccess = () => {
      const db = request.result;
      const tx = db.transaction('local', method === 'get' ? 'readonly' : 'readwrite');
      const store = tx.objectStore('local');
      const req = value === undefined ? store[method](id) : store[method](value, id);
      tx.oncomplete = () => {
        db.close();
        resolve(req.result);
      };
      tx.onabort = () => {
        db.close();
        reject(tx.error);
      };
    };
  });
}
const read = (id) => dbCall('get', id);
const player = (device) => [device.role, device.verify, device.encryption];
const nativeFormat = 'brunch.sealed/2';
const schema = (players) =>
  players.some((p) => p.length === 4) ? 'brunch.grants/2' : 'brunch.grants/1';
const label = (p, id, revision) => [
  p.format ?? 'brunch.sealed/1', p.grant, p.role, p.slot, id, revision,
];
async function seal(device, recipient, slot, text, catalog) {
  const id = crypto.randomUUID(),
    rev = catalog.revision;
  const p = { grant: catalog.pin, role: recipient[0], slot };
  const native = recipient.length === 4;
  ensure(native ? recipient[3] === nativeFormat : recipient.length === 3);
  if (native) p.format = nativeFormat;
  const header = label(p, id, rev);
  const pad = new Uint8Array(native ? 288 : 256);
  // Security.framework uses the empty OAEP label. Bind the same routing
  // fields inside the encrypted bytes as well as in the owner's signature.
  const params = { name: 'RSA-OAEP' };
  if (native) pad.set(new Uint8Array(await cryptoAPI.digest('SHA-256', encoded(header))));
  else params.label = encoded(header);
  pad.set(utf8(text), native ? 32 : 0);
  try {
    p.cipher = hex(await cryptoAPI.encrypt(params, await wrappingKey(recipient[2]), pad));
  } finally {
    pad.fill(0);
  }
  p.signature = await sign(device, [...header, p.cipher]);
  return {
    operation_id: id,
    scope_id: 'brunch',
    target_actor_id: 'mail',
    exchange_id: 'brunch.exchange',
    graph_revision: 1,
    expected_revision: rev,
    authority_epoch: 1,
    schema_version: 1,
    action: 'SealNote',
    payload: p,
  };
}
async function decrypt(device, catalog, reply, slot, nonce) {
  const { grant: g, pin } = catalog;
  const challenge = ['brunch.read/1', pin, device.role, slot, nonce, catalog.revision];
  ensure(
    reply.schema === 'brunch.inbox/1' &&
      JSON.stringify(reply.message) === JSON.stringify(challenge) &&
      Number.isSafeInteger(reply.revision) &&
      reply.revision === catalog.revision,
  );
  if (reply.letter === null) return null;
  const { packet: p, id, expected } = reply.letter;
  ensure(
    p.format === undefined &&
      p.slot === slot &&
      p.role === device.role &&
      p.grant === pin &&
      Number.isSafeInteger(expected) &&
      expected >= 0 &&
      expected < reply.revision,
  );
  const header = label(p, id, expected);
  const owner = await cryptoAPI.importKey('raw', bytes(g.owner, 32), 'Ed25519', false, ['verify']);
  ensure(
    await cryptoAPI.verify('Ed25519', owner, bytes(p.signature, 64), encoded([...header, p.cipher])),
  );
  const padded = new Uint8Array(
    await cryptoAPI.decrypt(
      { name: 'RSA-OAEP', label: encoded(header) },
      device.opener,
      bytes(p.cipher, 384),
    ),
  );
  ensure(padded.length === 256);
  const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true })
    .decode(padded)
    .replace(/\0+$/, '');
  padded.fill(0);
  ensure(validLine(text));
  return text;
}

const endpoint = '/v1/workspaces/brunch/commands';
const send = (api, op, command) => api(endpoint, { op, target: 'mail', command });
function download(publicGrant) {
  const a = el('a');
  a.href = URL.createObjectURL(new Blob([JSON.stringify(publicGrant)], { type: 'application/json' }));
  a.download = 'brunch-public-grants.json';
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

// This dialog is the only surface that may show the recipient's plaintext.
export async function openNotes({
  api,
  authenticated,
  inputHash,
  field,
  select,
  stat,
  show,
  role,
  shown,
  offline,
  publisher,
}) {
  const dialog = document.getElementById('review');
  if (dialog.open) return;
  const title = document.getElementById('change'),
    content = document.getElementById('diff');
  const buttons = document.getElementById('actions');
  let active = true,
    timer,
    busy = false;
  const close = () => {
    clear();
    dialog.close();
  };
  function clear() {
    active = false;
    clearTimeout(timer);
    window.removeEventListener('pagehide', close);
    dialog.removeEventListener('cancel', clear);
    content.replaceChildren();
    buttons.replaceChildren();
  }
  function screen(name, items, actions = []) {
    if (!active || !dialog.open) return;
    title.textContent = name;
    content.replaceChildren(...items);
    buttons.replaceChildren(
      button(name === 'Review private note' ? 'Cancel' : 'Close', close),
      ...actions,
    );
    content.scrollTop = 0;
  }
  const info = (text) => el('p', text);
  const problem = () =>
    screen('Private note unavailable', [
      info('Check the profile, pairing, show and expiration. No note was opened.'),
    ]);
  const act = (name, fn, style = 'solid') =>
    button(
      name,
      async () => {
        if (busy || !active) return;
        busy = true;
        try {
          await fn();
        } catch {
          problem();
        } finally {
          busy = false;
        }
      },
      style,
    );
  const pub = hex(publisher);
  const intro = () => [
    stat('Show', 'Brunch · r' + show.revision),
    el('small', 'Use separate browser profiles on this Mac. Synthetic examples only.'),
  ];
  function enroll() {
    const pick = select(
      'private-role',
      [
        ['Guitar', 'Guitar'],
        ['Vocal', 'Vocal'],
        ['Owner', 'Owner'],
      ],
      role === 'Mixer' ? 'Owner' : role,
    );
    screen(
      'Pair this browser',
      [
        ...intro(),
        field('Device role', pick),
        info('One role per profile. A public code needs approval before it gives access.'),
      ],
      [
        act('Review pairing', () => {
          const selected = pick.value;
          screen(
            'Review pairing',
            [
              ...intro(),
              stat('Role', selected),
              info('Create a local key for this profile. Clearing site data loses this key.'),
            ],
            [
              act('Back', enroll, ''),
              act('Create key', async () => {
                const device = await newDevice(selected);
                if (!active) return;
                await dbCall('add', 'device', device);
                await pairing(device);
              }),
            ],
          );
        }),
      ],
    );
  }
  const stamp = async (entry) => (await inputHash(entry)).slice(0, 24).match(/.{4}/g).join(' ');
  async function pairing(device) {
    if (device.role !== 'Owner') {
      const code = el('textarea');
      code.id = 'player-code';
      code.readOnly = true;
      code.rows = 3;
      code.value = JSON.stringify(player(device));
      code.onclick = () => code.select();
      return screen('Player pairing', [
        ...intro(),
        stat('Role', device.role),
        field('Public code for the owner', code),
        info('Compare this fingerprint with the owner’s review.'),
        el('code', await stamp(player(device))),
      ]);
    }
    const entries = el('textarea');
    entries.id = 'player-codes';
    entries.rows = 3;
    entries.spellcheck = false;
    entries.autocomplete = 'off';
    screen(
      'Pair performers',
      [
        ...intro(),
        field('Public player codes · one per line', entries),
        info(
          'Check each fingerprint with its player. The operator must approve the file when starting Studio.',
        ),
      ],
      [
        act('Review players', async () => {
          const players = entries.value
            .trim()
            .split(/\r?\n/)
            .map((t) => JSON.parse(t));
          ensure(players.length >= 1 && players.length <= 2);
          const list = [];
          for (const p of players) {
            ensure(
              Array.isArray(p) &&
                (p.length === 3 || (p.length === 4 && p[3] === nativeFormat)) &&
                ['Vocal', 'Guitar'].includes(p[0]) &&
                p[1] !== device.verify,
            );
            bytes(p[1], 32);
            await wrappingKey(p[2]);
            list.push(stat(p[3] ? 'Native player' : 'Player', p[0]), el('code', await stamp(p)));
          }
          for (let i = 0; i < 3; i++)
            ensure(new Set(players.map((p) => p[i])).size === players.length);
          const grant = {
            schema: schema(players),
            publisher: pub,
            manifest: show.manifest,
            issued: Date.now(),
            owner: device.verify,
            players,
          };
          screen(
            'Review players',
            [
              stat('Brunch', 'r' + show.revision),
              ...list,
              stat('Valid for', '4 hours'),
              info(
                'Start the same Studio with --note-grants and this public file. Use the same port.',
              ),
            ],
            [
              act('Back', () => pairing(device), ''),
              act('Save public file', () => {
                download(grant);
                close();
              }),
            ],
          );
        }),
      ],
    );
  }

  function retry(command) {
    screen(
      'Check delivery',
      [info('The reply is missing. Resending the same sealed request checks the original receipt.')],
      [act('Retry delivery', () => deliver(command))],
    );
  }
  async function deliver(command) {
    try {
      const result = await authenticated(await send(api, 'send', command));
      const r = result.receipt;
      ensure(
        result.schema === 'brunch.sealedReceipt/1' &&
          r.target === 'mail' &&
          r.scope === 'brunch' &&
          r.operation_id === command.operation_id &&
          r.input === (await inputHash(command)),
      );
      if (r.status === 'accepted') return retry(command);
      ensure(r.status === 'committed' && r.revision === command.expected_revision + 1);
      await dbCall('delete', 'pending');
      screen('Private note saved', [
        stat('For', command.payload.role),
        stat('Delivery revision', String(r.revision)),
        info('The player can now fetch the encrypted note.'),
      ]);
    } catch (error) {
      if ([400, 403, 409, 429].includes(error.status)) {
        await dbCall('delete', 'pending');
        return screen('Delivery refused', [
          info('Reconnect and check the approved pairing and show before reviewing again.'),
        ]);
      }
      retry(command);
    }
  }
  function compose(device, catalog) {
    const { players } = catalog.grant;
    const who = select(
      'private-player',
      players.map((p) => [p[0], p[0]]),
    );
    const options = show.rows.map((r, i) => [r.id, i + 1 + ' / ' + r.chart.title]);
    const where = select('private-slot', options, shown.id);
    const line = el('input');
    line.id = 'private-text';
    line.autocomplete = 'off';
    line.spellcheck = false;
    line.autocapitalize = 'off';
    const hint = el(
      'small',
      'One line up to 256 UTF-8 bytes. Replaces this player’s note for this occurrence.',
    );
    screen(
      'Private note',
      [
        stat('Brunch', 'r' + show.revision),
        field('Player', who),
        field('Occurrence', where),
        field('Note', line),
        hint,
      ],
      [
        act('Pair players', () => pairing(device), ''),
        act('Review note', async () => {
          if (!validLine(line.value)) {
            hint.className = 'alert';
            line.focus();
            return;
          }
          const text = line.value,
            target = where.value,
            recipient = players[who.selectedIndex];
          const position = options[where.selectedIndex][1];
          line.value = '';
          const command = await seal(device, recipient, target, text, catalog);
          screen(
            'Review private note',
            [
              stat('Only for', recipient[0]),
              el('code', await stamp(recipient)),
              stat('Show', 'Brunch · r' + show.revision),
              stat('Occurrence', position),
              el('p', text, 'private-line'),
              el('small', 'Only the encrypted note will be sent.'),
            ],
            [
              act('Send note', async () => {
                screen('Sending', [info('Checking the receipt…')]);
                await dbCall('add', 'pending', command);
                await deliver(command);
              }),
            ],
          );
        }),
      ],
    );
  }
  async function receive(device, catalog, signedGrant, cached, cacheId) {
    const entry = catalog.grant.players.find((p) => p[0] === role);
    ensure(device.role === role && JSON.stringify(entry) === JSON.stringify(player(device)));
    const nonce = offline ? cached.nonce : crypto.randomUUID();
    const message = ['brunch.read/1', catalog.pin, role, shown.id, nonce, catalog.revision];
    const letter = offline
      ? cached.letter
      : await send(api, 'inbox', { message, signature: await sign(device, message) });
    const reply = await authenticated(letter);
    const text = await decrypt(device, catalog, reply, shown.id, nonce);
    ensure(Date.now() < until(catalog.grant));
    if (!offline) await dbCall('put', cacheId, { signedGrant, letter, nonce });
    screen(
      'Private note',
      [
        stat('For', role),
        stat(
          'Occurrence',
          show.rows.findIndex((r) => r.id === shown.id) + 1 + ' / ' + shown.chart.title,
        ),
        stat('Source', offline ? 'Offline copy' : 'Studio'),
        el('p', text ?? 'No private note for this occurrence.', 'private-line'),
      ],
      [act('Pairing code', () => pairing(device), '')],
    );
  }

  dialog.addEventListener('cancel', clear);
  window.addEventListener('pagehide', close);
  dialog.showModal();
  screen('Private notes', [info('Checking this profile…')]);
  try {
    const device = await read('device');
    if (!device) return enroll();
    if (device.role !== 'Owner' && role !== device.role)
      return screen('Private notes', [info('Select the paired player role to open a note.')]);
    const cacheId = 'received/' + show.manifest + '/' + shown.id;
    const cached = offline ? await read(cacheId) : null;
    if (offline && (!cached || device.role === 'Owner')) return problem();
    let signedGrant;
    try {
      signedGrant = offline ? cached.signedGrant : await api('/v1/gigs/brunch/note-grant');
    } catch (e) {
      if (e.status === 403 || e.status === 404) return await pairing(device);
      throw e;
    }
    const catalog = await authenticated(signedGrant);
    const g = catalog.grant;
    ensure(
      catalog.schema === 'brunch.catalog/1' &&
        catalog.pin === (await inputHash(g)) &&
        g.schema === schema(g.players) &&
        g.publisher === pub &&
        g.manifest === show.manifest &&
        Date.now() >= g.issued &&
        Date.now() < until(g),
    );
    if (!active) return;
    timer = setTimeout(close, until(g) - Date.now());
    if (device.role === 'Owner') {
      ensure(device.verify === g.owner);
      const pending = await read('pending');
      if (pending) return retry(pending);
      return compose(device, catalog);
    }
    await receive(device, catalog, signedGrant, cached, cacheId);
  } catch {
    problem();
  }
}
