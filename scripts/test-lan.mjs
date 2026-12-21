import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { connect } from 'node:tls';
import assert from 'node:assert/strict';

const dir = mkdtempSync(join(tmpdir(), 'typeport-'));
const port = 13851;
// A disposable digest prevents the native executable from prompting for a
// pairing code on a headless runner. No device can authenticate in this test.
mkdirSync(join(dir, 'typeport'));
writeFileSync(join(dir, 'typeport', 'windows.device'), Buffer.alloc(32));
const child = spawn(process.argv[2], ['serve', '--lan', '--port', String(port)], {
  env: { ...process.env, XDG_CONFIG_HOME: dir, APPDATA: dir },
});
const stopped = once(child, 'exit');
const timer = setTimeout(() => child.kill(), 15000);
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
  async function request(path, connection) {
    const tls = connect({ ...options, minVersion: 'TLSv1.3' });
    try {
      await once(tls, 'secureConnect');
      assert.equal(tls.getPeerCertificate().fingerprint256.replaceAll(':', ''), fingerprint);
      // Do not half-close the client. A browser waits for the response before
      // sending more bytes, even when the server disables connection reuse.
      tls.write(`GET ${path} HTTP/1.1\r\nHost: 127.0.0.1:${port}\r\nConnection: ${connection}\r\n\r\n`);
      let data = '';
      for await (const chunk of tls) data += chunk;
      return data;
    } finally {
      tls.destroy();
    }
  }
  for (const connection of ['keep-alive', 'close']) {
    const page = await request('/', connection);
    assert.match(page, /^HTTP\/1\.1 200 /);
    assert.match(page, /id="pair-form"/);
  }
  assert.match(await request('/api/status', 'keep-alive'), /^HTTP\/1\.1 401 /);
  const notices = await request('/licenses.txt', 'keep-alive');
  assert.match(notices, /^HTTP\/1\.1 200 /);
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
