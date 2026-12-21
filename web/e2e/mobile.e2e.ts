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
