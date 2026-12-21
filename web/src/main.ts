import { delay, DirectMode, directWarning, isTransfer } from './direct';
import { messages, tooLarge, warning } from './policy';

type Target = { app: string; target_id: string; multiline: boolean };
type Status = { pc: string; mode: string; paste?: boolean };
type Operation = { path: string; body: { request_id: string; text: string; target_id?: string; direct?: boolean } };
const acknowledgements = {
  input: ['paste_dispatched', 'mock_paste'],
  clipboard: ['clipboard_written', 'mock_clipboard'],
};
const el = (id: string) => document.getElementById(id)!;
const text = el('text') as HTMLTextAreaElement;
const code = el('code') as HTMLInputElement;
const button = (id: string) => el(id) as HTMLButtonElement;
const pair = el('pair');
const writer = el('writer');
const feedback = el('feedback');
let target: Target | undefined;
let pinned = '';
let pasteSupported = true;
let connected = false;
let sending = false;
const direct = new DirectMode();
let paused = '';
let acknowledged = '';
let lastEdit = 0;
let frame = 0;
let retry: Operation | undefined;
let message = '';
let checking = false;
const delayLabel = delay / 1000 + 's';
el('delay').textContent = delayLabel;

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

function stopDirect(reason = '') {
  if (!direct.active) return;
  direct.stop();
  message = '';
  paused = reason;
  removeSentPrefix();
}

function countdown() {
  cancelAnimationFrame(frame);
  el('progress').hidden = !direct.waiting;
  if (!direct.waiting) {
    let label = 'Auto-send after ' + delayLabel;
    if (direct.composing) label = 'Composing…';
    else if (acknowledged && !pending()) label = 'Ready for more';
    update(el('direct-info'), label);
    return;
  }
  const ms = direct.remaining;
  update(el('direct-info'), 'Auto-send in ' + (Math.ceil(ms / 100) / 10).toFixed(1) + 's');
  el('bar').style.transform = 'scaleX(' + ms / delay + ')';
  frame = requestAnimationFrame(countdown);
}

function render() {
  const composing = direct.composing;
  const draft = pending();
  const changed = !!draft && !!pinned && target?.target_id !== pinned;
  const blocked = sending || composing || !connected || !draft.trim();
  const hint = warning(draft, !!target?.multiline);
  const unknown = !target?.target_id;
  writer.classList.toggle('direct', direct.active);
  button('manual').setAttribute('aria-pressed', String(!direct.active));
  button('direct').setAttribute('aria-pressed', String(direct.active));
  button('direct').disabled = !direct.active && (unknown || !connected || composing || sending || !!draft);
  el('direct-info').hidden = !direct.active;
  update(el('send-label'), direct.active ? 'Send now' : 'Send');
  countdown();
  button('accept').hidden = !changed || unknown || !connected;
  button('accept').disabled = sending || composing;
  button('send').disabled = blocked || changed || unknown || !!hint;
  button('copy').disabled = blocked || tooLarge(draft);
  button('clear').disabled = sending || composing || !text.value;
  const count = Array.from(draft).length;
  const unit = direct.active ? ' pending' : count === 1 ? ' character' : ' characters';
  update(el('count'), count.toLocaleString('en-US') + unit);
  let note = 'Both actions replace your PC clipboard.';
  let state = 'error';
  if (sending) {
    state = '';
    note = 'Sending…';
  } else if (!connected) {
    note = 'Reconnecting…';
  } else if (paused && !changed && !message) {
    note = paused;
  } else if (message) {
    note = messages[message] || 'No confirmation. Check your PC before retrying.';
    if (acknowledgements.input.includes(message) || acknowledgements.clipboard.includes(message)) {
      state = 'success';
    }
  } else if (unknown) {
    note = pasteSupported
      ? 'No active window. Use Copy only.'
      : 'Paste is unavailable in this session. Use Copy only.';
  } else if (changed) {
    note = 'The active window changed. Confirm the new target.';
  } else if (hint) {
    note = hint;
  } else {
    if (direct.active) note = 'Each send replaces your PC clipboard.';
    state = '';
  }
  feedback.className = state;
  update(feedback, note);
}

function requirePairing() {
  stopDirect();
  status('Not paired');
  pair.hidden = false;
  writer.hidden = true;
  el('mock').hidden = true;
  pasteSupported = true;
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
      pasteSupported = info.paste !== false;
    }
    const next = await api<Target>('target');
    if (document.hidden) return;
    if (!direct.matches(next.target_id)) stopDirect('Direct off. The active window changed.');
    if (sending) return;
    if (target && target.target_id !== next.target_id && !retry) message = '';
    target = next;
    el('app').textContent = !pasteSupported ? 'Copy only mode' : (target.app || 'Unknown app');
    status('Connected', 'online');
    pair.hidden = true;
    writer.hidden = false;
  } catch (e) {
    if ((e as Error).message === 'unauthorized') requirePairing();
    else {
      stopDirect('Direct off. Connection interrupted.');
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

// Keep the IME's text and selection intact throughout a Direct session.
// Only the suffix after the last acknowledged paste is eligible to send.
function pending() {
  return text.value.slice(acknowledged.length);
}

function canAutoSend() {
  return direct.matches(target?.target_id) && pinned === target?.target_id &&
    !document.hidden && connected && !sending && !direct.composing &&
    text.value.startsWith(acknowledged);
}

function schedule(editedAt = performance.now()) {
  if (!direct.active) return;
  lastEdit = editedAt;
  const value = pending();
  const reason = directWarning(value);
  if (reason) return stopDirect(reason);
  if (!canAutoSend()) return direct.cancel();
  direct.schedule(value, () => {
    if (!canAutoSend() || pending() !== value) {
      stopDirect('Direct off. Check the draft and target.');
      render();
      return;
    }
    void send('input');
  }, editedAt);
}

// On return to Manual, leave only unsent text unless the prefix was edited.
// Defer cleanup until composition ends, even if a reply arrives meanwhile.
function removeSentPrefix() {
  if (direct.active || !acknowledged || direct.composing) return;
  if (text.value.startsWith(acknowledged)) {
    text.setRangeText('', 0, acknowledged.length, 'preserve');
    if (!text.value) pinned = '';
  } else {
    paused = 'Direct off. Draft changed. Check your PC.';
  }
  acknowledged = '';
}

function edited() {
  if (!text.value) pinned = '';
  else if (!pinned) pinned = target?.target_id || 'unknown';
  message = '';
  if (!text.value.startsWith(acknowledged)) {
    acknowledged = '';
    retry = undefined;
    stopDirect('Direct off. Sent text changed. Check your PC.');
  }
  if (sending && retry?.body.direct) {
    if (!pending().startsWith(retry.body.text)) {
      stopDirect('Direct off. Draft changed. Check your PC.');
      retry = undefined;
    }
  } else {
    retry = undefined;
  }
  schedule();
  render();
}

async function send(path: 'input' | 'clipboard') {
  if (sending || direct.composing || button(path === 'input' ? 'send' : 'copy').disabled) return;
  if (path === 'clipboard') stopDirect();
  if (direct.active && (!canAutoSend() || directWarning(pending()))) return;
  direct.cancel();
  paused = '';
  if (!direct.active) text.focus({ preventScroll: true });
  const body: Operation['body'] = retry?.path === path ? retry.body : {
    request_id: crypto.randomUUID(), text: pending(),
    ...(path === 'input' ? { target_id: target?.target_id } : {}),
    ...(direct.active ? { direct: true } : {}),
  };
  retry = { path, body };
  sending = true;
  render();
  try {
    const result = await api<{ action: string }>(path, body);
    if (!acknowledgements[path].includes(result.action)) throw new Error('unknown');
    const unchanged = retry?.body === body;
    retry = undefined;
    if (body.direct && unchanged) {
      acknowledged += body.text;
      removeSentPrefix();
    } else if (unchanged && text.value === body.text && !direct.composing) {
      text.value = '';
      pinned = '';
    }
    if (!paused) message = result.action;
  } catch (e) {
    stopDirect();
    message = (e as Error).message || 'unknown';
    // An explicit rejection is final. A lost reply can only be retried manually.
    if (messages[message]) retry = undefined;
    if (message === 'unauthorized') requirePairing();
    if (message === 'target_changed') pinned = 'changed';
  } finally {
    sending = false;
    // An edit during the request may already have been idle for a second.
    schedule(lastEdit);
    render();
    void refresh();
  }
}

text.addEventListener('compositionstart', () => { direct.composition(true); render(); });
text.addEventListener('compositionend', () => {
  direct.composition(false);
  removeSentPrefix();
  schedule();
  render();
});
function transfer() {
  stopDirect('Direct off. Review pasted text before sending.');
  render();
}
text.addEventListener('paste', transfer);
text.addEventListener('drop', transfer);
function checkInput(event: Event) {
  if (!(event instanceof InputEvent)) return;
  if (isTransfer(event.inputType)) transfer();
  if (event.isComposing) direct.composition(true);
}
text.addEventListener('beforeinput', checkInput);
text.addEventListener('input', event => {
  checkInput(event);
  edited();
});
for (const control of writer.querySelectorAll('button')) {
  control.addEventListener('pointerdown', event => event.preventDefault());
}
button('direct').onclick = () => {
  if (direct.active || !connected || !target?.target_id || document.hidden ||
    sending || direct.composing || text.value) return;
  message = paused = pinned = '';
  direct.start(target.target_id);
  text.focus({ preventScroll: true });
  render();
};
button('manual').onclick = () => { stopDirect(); render(); };
button('accept').onclick = () => { pinned = target?.target_id || ''; paused = ''; edited(); };
button('clear').onclick = () => {
  text.value = acknowledged = paused = '';
  edited();
  text.focus();
};
button('send').onclick = () => void send('input');
button('copy').onclick = () => void send('clipboard');
function disconnect() {
  stopDirect('Direct off. Check the target before resuming.');
  status('Offline', 'offline');
  render();
}
window.addEventListener('offline', disconnect);
window.addEventListener('pagehide', disconnect);
document.addEventListener('visibilitychange', () => {
  if (document.hidden) disconnect();
  else void refresh();
});
setInterval(() => { if (!document.hidden && !writer.hidden) void refresh(); }, 1500);
void refresh();
