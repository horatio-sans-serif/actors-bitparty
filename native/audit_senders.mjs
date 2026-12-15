// Read the app's two generated blocks independently of Swift and the mixer.
import { createDecipheriv, hkdfSync, randomBytes, randomUUID } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import assert from 'node:assert/strict';

const app = process.argv[2];
const pin = {epoch: 4, manifest: 'a'.repeat(64), revision: 11, signer: Buffer.alloc(32, 2).toString('base64')};
const attempt = randomUUID().toUpperCase();
const counts = {};
let refused = 0;
function invoke(source, input, ok) {
  const { status, stdout, signal, error } = spawnSync(app, ['--line-source', source], {
    input, maxBuffer: 4096, timeout: 4000,
  });
  assert.ifError(error);
  assert.equal(signal, null);
  assert.equal(status, ok ? 0 : 1);
  if (ok) return JSON.parse(stdout);
  assert.equal(stdout.length, 0);
  refused += 1;
}

for (const [strip, role, source, value] of [[1, 'Guitar', 'A', 2097152], [2, 'Vocal', 'B', 4194304]]) {
  const route = {channel: 1, id: 'brunch.' + role.toLowerCase(), role, source, strip};
  const secret = randomBytes(32);
  const req = {pin, attempt, route, secret: secret.toString('base64')};
  const input = JSON.stringify(req);
  const response = invoke(source, input, true);
  assert.equal(response.source, source);
  const block = Buffer.from(response.packet, 'base64');
  assert.equal(block.length, 328);
  const expected = Buffer.alloc(12);
  expected.writeUInt16BE(0x8060);
  expected.writeUInt32BE(strip, 8);
  assert.deepEqual(block.subarray(0,12), expected);
  const info = 'brunch.synthetic/1' + JSON.stringify(pin) + JSON.stringify(route);
  const key = hkdfSync('sha256', secret, attempt, info, 32);
  const stream = createDecipheriv('aes-256-gcm', key, block.subarray(12,24));
  const line = {channels:1,epoch:pin.epoch,gig:pin.manifest,label:role,player:strip,ssrc:strip};
  stream.setAAD(Buffer.concat([Buffer.from(JSON.stringify(line)), expected]));
  stream.setAuthTag(block.subarray(-16));
  const data = Buffer.concat([stream.update(block.subarray(24,-16)),stream.final()]);
  assert.equal(data.length, 288);
  for (let i=0; i<data.length; i+=3) assert.equal(data.readIntBE(i,3),value);
  counts[role] = data.length / 3;
  invoke(source === 'A' ? 'B' : 'A',input,false);
  invoke(source, JSON.stringify({...req,route:{...route,channel:2}}),false);
  invoke(source, JSON.stringify({...req,secret:''}),false);
}
invoke('A',Buffer.alloc(2049),false);
invoke('A','{',false);
console.log(JSON.stringify({frames: counts, refused}));
