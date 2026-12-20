import { messages, tooLarge, warning } from './policy';

type Target = { app: string; target_id: string; multiline: boolean };
type Status = { pc: string; mode: string };
type Operation = { path: string; body: { request_id: string; text: string; target_id?: string } };
const el = (id: string) => document.getElementById(id)!;
const text = el('text') as HTMLTextAreaElement;
const code = el('code') as HTMLInputElement;
const button = (id: string) => el(id) as HTMLButtonElement;
const pair = el('pair');
const writer = el('writer');
const feedback = el('feedback');
let target: Target | undefined;
let pinned = '';
let connected = false;
let sending = false;
let composing = false;
let retry: Operation | undefined;
let message = '';
let checking = false;

function update(node: HTMLElement, value: string) {
  // Avoid repeated live-region announcements on each target poll.
  if (node.textContent !== value) node.textContent = value;
}

async function api<T>(path: string, body?: object): Promise<T> {
  const response = await fetch('/api/' + path, {
    method: body ? 'POST' : 'GET',
    headers: body ? { 'Content-Type': 'application/json', 'X-Typeport': '1' } : {},
    body: body ? JSON.stringify(body) : undefined,
    signal: AbortSignal.timeout(7000),
    redirect: 'error',
  });
  const result = await response.json();
  if (!response.ok) throw new Error(result.error);
  return result;
}

function status(label: string, state = '') {
  update(el('status'), label);
  el('status').className = state;
  connected = state === 'online';
}

function render() {
  const draft = text.value;
  const changed = !!draft && !!pinned && target?.target_id !== pinned;
  const blocked = sending || composing || !connected || !draft.trim();
  const hint = warning(draft, !!target?.multiline);
  const unknown = !target?.target_id;
  button('accept').hidden = !changed || unknown || !connected;
  button('accept').disabled = sending || composing;
  button('send').disabled = blocked || changed || unknown || !!hint;
  button('copy').disabled = blocked || tooLarge(draft);
  button('clear').disabled = sending || composing || !draft;
  const count = Array.from(draft).length;
  el('count').textContent = count === 1 ? '1 character' : count.toLocaleString('en-US') + ' characters';
  let note = 'Both actions replace your PC clipboard.';
  let state = 'error';
  if (sending) {
    state = '';
    note = 'Sending…';
  } else if (!connected) {
    note = 'Reconnecting…';
  } else if (message) {
    note = messages[message] || 'No confirmation. Check your PC before retrying.';
    if (['paste_dispatched', 'clipboard_written', 'mock_clipboard', 'mock_paste'].includes(message)) {
      state = 'success';
    }
  } else if (unknown) {
    note = 'No active window. Use Copy only.';
  } else if (changed) {
    note = 'The active window changed. Confirm the new target.';
  } else if (hint) {
    note = hint;
  } else {
    state = '';
  }
  feedback.className = state;
  update(feedback, note);
}

function requirePairing() {
  status('Not paired');
  pair.hidden = false;
  writer.hidden = true;
  el('mock').hidden = true;
  target = undefined;
}

async function refresh() {
  if (checking || sending) return;
  checking = true;
  try {
    if (!connected) {
      const info = await api<Status>('status');
      el('pc').textContent = info.pc;
      el('mock').hidden = info.mode !== 'mock';
    }
    const next = await api<Target>('target');
    if (sending || document.hidden) return;
    if (target && target.target_id !== next.target_id && !retry) message = '';
    target = next;
    el('app').textContent = target.app || 'Unknown app';
    status('Connected', 'online');
    pair.hidden = true;
    writer.hidden = false;
  } catch (e) {
    if ((e as Error).message === 'unauthorized') requirePairing();
    else {
      status('Offline', 'offline');
      if (writer.hidden) {
        pair.hidden = false;
        el('pair-error').textContent = 'Check that typeport is running on your PC.';
      }
    }
  } finally {
    checking = false;
    render();
  }
}

el('pair-form').addEventListener('submit', async (event) => {
  event.preventDefault();
  if (button('connect').disabled) return;
  if (!code.validity.valid) {
    el('pair-error').textContent = 'Enter all 6 digits of the pairing code.';
    code.focus();
    return;
  }
  button('connect').disabled = true;
  el('pair-error').textContent = '';
  try {
    await api('pair', { code: code.value });
    code.value = '';
    await refresh();
    text.focus();
  } catch (e) {
    el('pair-error').textContent = messages[(e as Error).message] || 'Could not connect to your PC.';
    code.select();
  } finally {
    button('connect').disabled = false;
  }
});

function edited() {
  if (!text.value) pinned = '';
  else if (!pinned) pinned = target?.target_id || 'unknown';
  message = '';
  retry = undefined;
  render();
}

async function send(path: 'input' | 'clipboard') {
  if (sending || composing || button(path === 'input' ? 'send' : 'copy').disabled) return;
  text.focus({ preventScroll: true });
  const body = retry?.path === path ? retry.body : {
    request_id: crypto.randomUUID(), text: text.value,
    ...(path === 'input' ? { target_id: target?.target_id } : {}),
  };
  retry = { path, body };
  sending = true;
  render();
  try {
    const result = await api<{ action: string }>(path, body);
    const unchanged = retry?.body === body;
    retry = undefined;
    if (unchanged && text.value === body.text && !composing) {
      text.value = '';
      pinned = '';
    }
    message = result.action;
  } catch (e) {
    message = (e as Error).message || 'unknown';
    // An explicit server rejection is final. Reuse the ID for lost replies.
    if (messages[message]) retry = undefined;
    if (message === 'unauthorized') requirePairing();
    if (message === 'target_changed') pinned = 'changed';
  } finally {
    sending = false;
    render();
    void refresh();
  }
}

text.addEventListener('compositionstart', () => { composing = true; render(); });
text.addEventListener('compositionend', () => { composing = false; render(); });
text.addEventListener('input', edited);
for (const control of writer.querySelectorAll('button')) {
  control.addEventListener('pointerdown', event => event.preventDefault());
}
button('accept').onclick = () => { pinned = target?.target_id || ''; edited(); };
button('clear').onclick = () => { text.value = ''; edited(); text.focus(); };
button('send').onclick = () => void send('input');
button('copy').onclick = () => void send('clipboard');
document.addEventListener('visibilitychange', () => {
  if (document.hidden) {
    connected = false;
    render();
  } else void refresh();
});
setInterval(() => { if (!document.hidden && !writer.hidden) void refresh(); }, 1500);
void refresh();
