import { tooLarge } from './policy';

export const delay = 2500;

export function directWarning(value: string) {
  if (tooLarge(value)) return 'Direct off. Text exceeds 16 KiB.';
  if (/[\r\n\t\u2028\u2029]/u.test(value)) return 'Direct off. Review line breaks or tabs.';
  return '';
}

export function isTransfer(type: string) {
  return type.startsWith('insertFromPaste') || type === 'insertFromDrop';
}

// Only a fresh edit or completion of a pending send can arm the timer.
// Reconnecting, polling the target and rendering never start one.
export class DirectMode {
  private destination = '';
  private timer?: ReturnType<typeof setTimeout>;
  private generation = 0;
  private deadline = 0;
  composing = false;

  get active() { return !!this.destination; }
  get waiting() { return this.timer !== undefined; }
  get remaining() { return Math.max(0, this.deadline - performance.now()); }

  start(target: string) {
    this.cancel();
    this.destination = target;
  }

  stop() {
    this.cancel();
    this.destination = '';
  }

  matches(target?: string) {
    return this.active && this.destination === target;
  }

  composition(active: boolean) {
    this.composing = active;
    this.cancel();
  }

  cancel() {
    ++this.generation;
    clearTimeout(this.timer);
    this.timer = undefined;
  }

  schedule(value: string, send: () => void, editedAt = performance.now()) {
    this.cancel();
    if (!this.active || this.composing || !value.trim() || directWarning(value)) return;
    const generation = this.generation;
    this.deadline = editedAt + delay;
    this.timer = setTimeout(() => {
      if (generation !== this.generation) return;
      this.timer = undefined;
      send();
    }, Math.ceil(this.remaining));
  }
}
