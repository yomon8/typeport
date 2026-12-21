import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { Agent, get } from 'node:https';
import { setTimeout as delay } from 'node:timers/promises';
import { connect } from 'node:tls';
import assert from 'node:assert/strict';

const dir = mkdtempSync(join(tmpdir(), 'typeport-'));
const port = 13851;
// Disposable digests prevent native executables from prompting for a
// pairing code on a headless runner. No device can authenticate in this test.
mkdirSync(join(dir, 'typeport'));
writeFileSync(join(dir, 'typeport', 'windows.device'), Buffer.alloc(32));
writeFileSync(join(dir, 'typeport', 'linux.device'), Buffer.alloc(32));
const child = spawn(process.argv[2], ['serve', '--lan', '--port', String(port)], {
  env: { ...process.env, XDG_CONFIG_HOME: dir, APPDATA: dir },
});
const stopped = once(child, 'exit');
const timer = setTimeout(() => child.kill(), 30000);
const options = { host: '127.0.0.1', port, rejectUnauthorized: false };
try {
  let local = false;
  let fingerprint;
  for await (const line of createInterface({ input: child.stdout })) {
    if (line.includes('https://127.0.0.1:')) local = true;
    else if (local && line.includes('Certificate SHA-256:')) {
      fingerprint = line.split(': ').at(-1);
      local = false;
    }
    if (line.includes('Ctrl+C to stop')) break;
  }
  assert.ok(fingerprint);
  // Like the browser, read framed HTTP responses without waiting for EOF.
  const agent = new Agent({ keepAlive: true, maxSockets: 1, maxCachedSessions: 0 });
  async function request(path, status, connection = 'keep-alive') {
    const req = get({
      ...options, agent, path, minVersion: 'TLSv1.3', headers: { connection },
    });
    const [res] = await once(req, 'response');
    const socket = res.socket;
    assert.equal(socket.getPeerCertificate().fingerprint256.replaceAll(':', ''), fingerprint);
    assert.equal(res.statusCode, status);
    let data = '';
    for await (const chunk of res) data += chunk;
    return { socket, data };
  }
  const page = await request('/', 200);
  assert.match(page.data, /id="pair-form"/);
  // Cross the old 10-second connection deadline while polling at UI cadence.
  for (let i = 0; i < 7; i++) {
    await delay(1500);
    const target = await request('/api/target', 401);
    assert.equal(target.socket === page.socket, true, 'Target polling should reuse TLS');
  }
  const { data: notices } = await request('/licenses.txt', 200);
  const last = await request('/', 200, 'close');
  assert.match(last.data, /id="pair-form"/);
  agent.destroy();
  assert.ok(notices.length > 16384);
  if (process.platform === 'win32') {
    assert.match(notices, /\bschannel \d/);
    assert.doesNotMatch(notices, /\brustls-pure \d/);
  } else {
    assert.match(notices, /\brustls-pure \d/);
    assert.doesNotMatch(notices, /\bschannel \d/);
  }
  const old = connect({ ...options, maxVersion: 'TLSv1.2' });
  await assert.rejects(once(old, 'secureConnect'));
} finally {
  clearTimeout(timer);
  child.kill('SIGINT');
  await stopped;
  rmSync(dir, { recursive: true, force: true });
}
