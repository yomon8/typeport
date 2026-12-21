import { expect, test, type Page } from '@playwright/test';
import { spawn, type ChildProcess } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';

const origin = 'http://127.0.0.1:13849';
let child: ChildProcess;
let config: string;
let code: string;

test.beforeEach(async ({ page }) => {
  config = mkdtempSync(join(tmpdir(), 'typeport-'));
  const binary = process.platform === 'win32' ? '../dist/typeport-mock.exe' : '../dist/typeport-mock';
  child = spawn(binary, ['serve', '--port', '13849'], {
    env: { ...process.env, XDG_CONFIG_HOME: config, APPDATA: config },
  });
  for await (const line of createInterface({ input: child.stdout! })) {
    const found = line.match(/Pairing code: (\d{6})\b/);
    if (found) { code = found[1]; break; }
  }
  if (!code) throw new Error('Mock startup failed');
  await page.goto(origin);
  await expect(page.locator('#pair')).toBeVisible();
});

test.afterEach(async () => {
  if (child.exitCode === null) {
    const stopped = once(child, 'exit');
    child.kill('SIGINT');
    const [status] = await stopped;
    // Node terminates Windows children directly when sending SIGINT.
    if (process.platform !== 'win32') expect(status).toBe(0);
  }
  rmSync(config, { recursive: true, force: true });
  code = '';
});

async function pair(page: Page) {
  await page.locator('#code').fill(code);
  await page.locator('#connect').tap();
  await expect(page.locator('#app')).toHaveText('Notepad.exe');
  await expect(page.locator('#mock')).toBeVisible();
}

async function fits(page: Page) {
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await expect(page.locator('#send')).toBeInViewport({ ratio: 1 });
  await expect(page.locator('#copy')).toBeInViewport({ ratio: 1 });
}

test('pair once, compose, send, copy and clear on phone', async ({ page }, info) => {
  await page.screenshot({ path: info.outputPath('pair.png') });
  await page.locator('#code').fill(code === '000000' ? '111111' : '000000');
  await page.locator('#connect').tap();
  await expect(page.locator('#pair-error')).toContainText('Invalid or expired code');
  await pair(page);
  await page.reload();
  await expect(page.locator('#status')).toHaveText('Connected');
  const text = page.locator('#text');
  await text.fill('Hello 🎙️\n# Markdown');
  await fits(page);
  await page.screenshot({ path: info.outputPath('light.png') });
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.setViewportSize({ width: 360, height: 376 });
  await fits(page);
  await page.screenshot({ path: info.outputPath('dark.png') });
  await text.dispatchEvent('compositionstart');
  await expect(page.locator('#send')).toBeDisabled();
  await expect(page.locator('#copy')).toBeDisabled();
  await text.dispatchEvent('compositionend');
  await page.locator('#send').tap();
  await expect(page.locator('#feedback')).toContainText('No text was pasted');
  await expect(text).toHaveValue('');
  await expect(text).toBeFocused();
  await text.fill('Copy this');
  await page.locator('#copy').tap();
  await expect(page.locator('#feedback')).toContainText('Nothing was copied');
  await text.fill('Clear this');
  await page.locator('#clear').tap();
  await expect(text).toHaveValue('');
});

test('failed response preserves draft and lost response reuses request ID', async ({ page }) => {
  await pair(page);
  const text = page.locator('#text');
  await text.fill('Draft');
  const ids: string[] = [];
  await page.route('**/api/input', async route => {
    ids.push(route.request().postDataJSON().request_id);
    if (ids.length === 1) {
      await route.fetch();
      await route.abort();
    } else await route.continue();
  });
  await page.locator('#send').tap();
  await expect(page.locator('#feedback')).toContainText('No confirmation');
  await expect(text).toHaveValue('Draft');
  await page.locator('#send').tap();
  await expect(text).toHaveValue('');
  expect(ids).toHaveLength(2);
  expect(ids[1]).toEqual(ids[0]);
});

test('blocks duplicate taps and retains newer edits', async ({ page }) => {
  await pair(page);
  const text = page.locator('#text');
  await text.fill('First message');
  let resume!: () => void;
  const hold = new Promise<void>(resolve => { resume = resolve; });
  let count = 0;
  await page.route('**/api/input', async route => {
    count++;
    await hold;
    await route.continue();
  });
  await page.locator('#send').tap();
  await expect(page.locator('#send')).toBeDisabled();
  await page.locator('#send').dispatchEvent('click');
  await text.fill('Next message');
  resume();
  await expect(page.locator('#feedback')).toContainText('No text was pasted');
  await expect(text).toHaveValue('Next message');
  expect(count).toBe(1);
});

test('changing windows requires confirmation and terminal multiline stays copy-only', async ({ page }) => {
  await pair(page);
  await page.locator('#text').fill('1\n2');
  await page.route('**/api/target', route => route.fulfill({ json: {
    app: 'WindowsTerminal.exe', target_id: 'new', multiline: false,
  } }));
  await expect(page.locator('#accept')).toBeVisible();
  await expect(page.locator('#send')).toBeDisabled();
  await page.locator('#accept').tap();
  await expect(page.locator('#feedback')).toContainText('multiple lines');
  await expect(page.locator('#send')).toBeDisabled();
  await page.locator('#copy').tap();
  await expect(page.locator('#feedback')).toContainText('Nothing was copied');
});

test('a rejected paste keeps the draft until the destination is confirmed', async ({ page }) => {
  await pair(page);
  await page.locator('#text').fill('Review this');
  await page.route('**/api/input', route => route.fulfill({
    status: 409, json: { error: 'target_changed' },
  }));
  await page.locator('#send').tap();
  await expect(page.locator('#feedback')).toContainText('Paste canceled');
  await expect(page.locator('#text')).toHaveValue('Review this');
  await expect(page.locator('#send')).toBeDisabled();
  await page.locator('#accept').tap();
  await expect(page.locator('#send')).toBeEnabled();
});

test('English pairing form validates six digits before contacting the PC', async ({ page }) => {
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  const field = page.getByLabel('Pairing code');
  await expect(field).toHaveAttribute('maxlength', '6');
  await expect(field).toHaveAttribute('placeholder', '000000');
  const connect = page.getByRole('button', { name: 'Connect' });
  let requests = 0;
  page.on('request', request => {
    if (request.url().endsWith('/api/pair')) requests++;
  });
  for (const invalid of ['', '12345', '12345a']) {
    await field.fill(invalid);
    await connect.tap();
    await expect(page.locator('#pair-error')).toContainText('Enter all 6 digits');
  }
  expect(requests).toBe(0);
  await pair(page);
  expect(requests).toBe(1);
  await expect(page.getByRole('button', { name: 'Copy only' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Send' })).toBeVisible();
  await page.getByLabel('Text', { exact: true }).fill('a');
  await expect(page.locator('#count')).toHaveText('1 character');
  await page.locator('#text').fill('\u65e5\u672c\u8a9e');
  await expect(page.locator('#count')).toHaveText('3 characters');
});

test('Direct waits for IME confirmation and sends only new text', async ({ page }, info) => {
  await pair(page);
  const text = page.locator('#text');
  const sent: string[] = [];
  await page.route('**/api/input', async route => {
    const body = route.request().postDataJSON();
    expect(body.direct).toBe(true);
    expect(body.target_id).toBeTruthy();
    sent.push(body.text);
    await route.continue();
  });
  await text.fill('Manual');
  await expect(page.locator('#direct')).toBeDisabled();
  await page.locator('#clear').tap();
  await page.locator('#direct').tap();
  await expect(text).toBeFocused();
  await expect(page.locator('#send')).toHaveText('Send now');
  const ime = await page.context().newCDPSession(page);
  await ime.send('Input.imeSetComposition', { text: 'げんざい', selectionStart: 4, selectionEnd: 4 });
  await expect(page.locator('#direct-info')).toHaveText('Composing…');
  await page.waitForTimeout(2600);
  expect(sent).toEqual([]);
  await ime.send('Input.insertText', { text: '現在の' });
  await page.waitForTimeout(1300);
  expect(sent).toEqual([]);
  await ime.send('Input.insertText', { text: 'コードを' });
  await expect(page.locator('#progress')).toBeVisible();
  await expect(page.locator('#count')).toHaveText('7 pending');
  await fits(page);
  await page.screenshot({ path: info.outputPath('direct-light.png') });
  const height = await text.evaluate(el => el.clientHeight);
  await expect(page.locator('#count')).toHaveText('0 pending');
  await expect(text).toHaveValue('現在のコードを');
  expect(await text.evaluate(el => el.clientHeight)).toBe(height);
  await expect(page.locator('#send')).toBeDisabled();
  await expect(page.locator('#copy')).toBeDisabled();
  await expect(text).toBeFocused();
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.setViewportSize({ width: 360, height: 376 });
  await ime.send('Input.imeSetComposition', { text: 'れびゅー', selectionStart: 4, selectionEnd: 4 });
  await ime.send('Input.insertText', { text: 'レビューしてください' });
  await expect(page.locator('#count')).toHaveText('10 pending');
  await fits(page);
  await page.screenshot({ path: info.outputPath('direct-dark.png') });
  await expect(page.locator('#count')).toHaveText('0 pending');
  await expect(text).toHaveValue('現在のコードをレビューしてください');
  await expect(text).toBeFocused();
  expect(sent).toEqual(['現在のコードを', 'レビューしてください']);
  await page.locator('#clear').tap();
  await expect(text).toHaveValue('');
  await expect(page.locator('#direct')).toHaveAttribute('aria-pressed', 'true');
  await page.reload();
  await expect(page.locator('#manual')).toHaveAttribute('aria-pressed', 'true');
});

test('Direct cancels on clear, mode switch, paste, drop, newline or copy', async ({ page }) => {
  await pair(page);
  const text = page.locator('#text');
  const direct = page.locator('#direct');
  const manual = page.locator('#manual');
  let sends = 0;
  page.on('request', r => { if (r.url().endsWith('/api/input')) sends++; });
  await direct.tap();
  await text.fill('clear');
  await page.locator('#clear').tap();
  await text.fill('stop');
  await manual.tap();
  await page.locator('#clear').tap();
  for (const type of ['paste', 'drop']) {
    await direct.tap();
    await text.fill('draft');
    await text.dispatchEvent(type);
    await text.fill('pasted');
    await expect(manual).toHaveAttribute('aria-pressed', 'true');
    await page.locator('#clear').tap();
  }
  await direct.tap();
  await text.fill('a\nb');
  await expect(manual).toHaveAttribute('aria-pressed', 'true');
  await page.locator('#clear').tap();
  await direct.tap();
  await text.fill('copy');
  await page.locator('#copy').tap();
  await expect(text).toHaveValue('');
  await expect(manual).toHaveAttribute('aria-pressed', 'true');
  await page.waitForTimeout(2600);
  expect(sends).toBe(0);
});

test('Direct preserves appended text through a delayed response and ongoing composition', async ({ page }) => {
  await pair(page);
  const text = page.locator('#text');
  const sent: string[] = [];
  let release!: () => void;
  const hold = new Promise<void>(resolve => { release = resolve; });
  await page.route('**/api/input', async route => {
    sent.push(route.request().postDataJSON().text);
    await hold;
    await route.continue();
  });
  await page.locator('#direct').tap();
  await text.fill('first🙂');
  await page.locator('#send').tap();
  await expect.poll(() => sent.length).toBe(1);
  await text.dispatchEvent('compositionstart');
  await text.fill('first🙂続き');
  release();
  await expect(page.locator('#feedback')).toContainText('No text was pasted');
  await expect(text).toHaveValue('first🙂続き');
  await text.dispatchEvent('compositionend');
  await expect(page.locator('#count')).toHaveText('2 pending');
  await expect(page.locator('#count')).toHaveText('0 pending');
  await expect(text).toHaveValue('first🙂続き');
  expect(sent).toEqual(['first🙂', '続き']);
});

test('Direct sends or copies only the suffix after the first acknowledgement', async ({ page }) => {
  await pair(page);
  const text = page.locator('#text');
  const writes: string[] = [];
  page.on('request', request => {
    if (/\/api\/(input|clipboard)$/.test(request.url())) writes.push(request.postDataJSON().text);
  });
  for (const action of ['manual', 'copy', 'paste']) {
    await page.locator('#direct').tap();
    await text.fill('先頭🙂');
    await page.locator('#send').tap();
    await expect(page.locator('#count')).toHaveText('0 pending');
    await page.keyboard.insertText(' 続き');
    await expect(page.locator('#count')).toHaveText('3 pending');
    if (action === 'paste') {
      await text.dispatchEvent('paste');
      await page.keyboard.insertText('追加');
    } else {
      await page.locator('#' + action).tap();
    }
    await expect(page.locator('#manual')).toHaveAttribute('aria-pressed', 'true');
    if (action !== 'copy') {
      await expect(text).toHaveValue(action === 'paste' ? ' 続き追加' : ' 続き');
      await page.locator('#send').tap();
    }
    await expect(text).toHaveValue('');
  }
  expect(writes).toEqual(['先頭🙂', ' 続き', '先頭🙂', ' 続き', '先頭🙂', ' 続き追加']);
});

test('Direct stops if the IME revises already sent text', async ({ page }) => {
  await pair(page);
  const text = page.locator('#text');
  const sent: string[] = [];
  page.on('request', request => {
    if (request.url().endsWith('/api/input')) sent.push(request.postDataJSON().text);
  });
  await page.locator('#direct').tap();
  await text.fill('きょうは');
  await page.locator('#send').tap();
  await expect(page.locator('#count')).toHaveText('0 pending');
  await text.fill('今日は晴れ');
  await expect(page.locator('#manual')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('#feedback')).toContainText('Sent text changed');
  await page.waitForTimeout(2600);
  await expect(text).toHaveValue('今日は晴れ');
  expect(sent).toEqual(['きょうは']);
});

test('Direct keeps corrections to an in-flight send for manual review', async ({ page }) => {
  await pair(page);
  const text = page.locator('#text');
  let release!: () => void;
  const hold = new Promise<void>(resolve => { release = resolve; });
  const sent: string[] = [];
  await page.route('**/api/input', async route => {
    sent.push(route.request().postDataJSON().text);
    await hold;
    await route.continue();
  });
  await page.locator('#direct').tap();
  await text.fill('first');
  await page.locator('#send').tap();
  await expect.poll(() => sent.length).toBe(1);
  await text.fill('corrected');
  release();
  await expect(page.locator('#feedback')).toContainText('Draft changed');
  await expect(page.locator('#manual')).toHaveAttribute('aria-pressed', 'true');
  await page.waitForTimeout(2600);
  await expect(text).toHaveValue('corrected');
  expect(sent).toEqual(['first']);
});

test('Direct stops if the server detects a window switch before the next poll', async ({ page }) => {
  await pair(page);
  await page.route('**/api/input', async route => {
    const body = route.request().postDataJSON();
    expect(body.direct).toBe(true);
    await route.continue({ postData: JSON.stringify({ ...body, target_id: 'stale' }) });
  });
  await page.locator('#direct').tap();
  await page.locator('#text').fill('keep me');
  await expect(page.locator('#manual')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('#accept')).toBeVisible();
  await expect(page.locator('#text')).toHaveValue('keep me');
  await expect(page.locator('#send')).toBeDisabled();
});

test('Direct keeps the draft when the reply does not confirm a paste', async ({ page }) => {
  await pair(page);
  await page.route('**/api/input', route => route.fulfill({ json: { action: 'clipboard_written' } }));
  await page.locator('#direct').tap();
  await page.locator('#text').fill('keep me');
  await page.locator('#send').tap();
  await expect(page.locator('#feedback')).toContainText('No confirmation');
  await expect(page.locator('#text')).toHaveValue('keep me');
  await expect(page.locator('#manual')).toHaveAttribute('aria-pressed', 'true');
});

test('Direct stops on a lost reply and only a manual retry reuses the ID', async ({ page }) => {
  await pair(page);
  await page.locator('#direct').tap();
  await page.locator('#text').fill('sent');
  await page.locator('#send').tap();
  await expect(page.locator('#count')).toHaveText('0 pending');
  const ids: string[] = [];
  await page.route('**/api/input', async route => {
    expect(route.request().postDataJSON().text).toBe('lost');
    ids.push(route.request().postDataJSON().request_id);
    if (ids.length === 1) {
      await route.fetch();
      await route.abort();
    } else await route.continue();
  });
  await page.keyboard.insertText('lost');
  await expect(page.locator('#feedback')).toContainText('No confirmation');
  await expect(page.locator('#text')).toHaveValue('lost');
  await expect(page.locator('#manual')).toHaveAttribute('aria-pressed', 'true');
  await page.waitForTimeout(2600);
  expect(ids).toHaveLength(1);
  await page.locator('#send').tap();
  await expect(page.locator('#text')).toHaveValue('');
  expect(ids).toEqual([ids[0], ids[0]]);
});

test('Direct stays off after disconnect, hiding or target changes', async ({ page }) => {
  await pair(page);
  const text = page.locator('#text');
  const manual = page.locator('#manual');
  let sends = 0;
  page.on('request', r => { if (r.url().endsWith('/api/input')) sends++; });
  for (const event of ['offline', 'pagehide']) {
    await page.locator('#direct').tap();
    await text.fill('preserve');
    await page.evaluate(name => window.dispatchEvent(new Event(name)), event);
    await expect(manual).toHaveAttribute('aria-pressed', 'true');
    await page.waitForTimeout(1600);
    await expect(text).toHaveValue('preserve');
    await page.locator('#clear').tap();
  }
  await page.locator('#direct').tap();
  await page.route('**/api/target', route => route.fulfill({ json: {
    app: 'WindowsTerminal.exe', target_id: 'changed', multiline: false,
  } }));
  await text.fill('changed');
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
  await expect(page.locator('#accept')).toBeVisible();
  await expect(manual).toHaveAttribute('aria-pressed', 'true');
  await page.waitForTimeout(2600);
  expect(sends).toBe(0);
});

test('Copy-only session disables Send and Direct while Copy only works', async ({ page }) => {
  await page.route('**/api/status', route => route.fulfill({
    json: { pc: 'linux-pc', mode: 'linux', paste: false },
  }));
  await page.route('**/api/target', route => route.fulfill({
    json: { app: '', target_id: '', multiline: false },
  }));
  await page.locator('#code').fill(code);
  await page.locator('#connect').tap();
  await expect(page.locator('#app')).toHaveText('Copy only mode');
  await expect(page.locator('#mock')).toBeHidden();
  await expect(page.locator('#feedback')).toContainText('Paste is unavailable in this session');
  await expect(page.locator('#direct')).toBeDisabled();
  await expect(page.locator('#send')).toBeDisabled();
  const text = page.locator('#text');
  await text.fill('Wayland copy\nsecond line');
  await fits(page);
  await expect(page.locator('#send')).toBeDisabled();
  await expect(page.locator('#copy')).toBeEnabled();
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.setViewportSize({ width: 360, height: 376 });
  await fits(page);
  await page.locator('#copy').tap();
  await expect(page.locator('#feedback')).toContainText('Nothing was copied');
  await expect(text).toHaveValue('');
});
