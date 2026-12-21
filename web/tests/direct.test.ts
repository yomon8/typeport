import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DirectMode, directWarning, isTransfer } from '../src/direct';

describe('Direct mode', () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  it('batches speech across short pauses and waits 2.5 seconds after the last edit', () => {
    const mode = new DirectMode();
    const send = vi.fn();
    mode.schedule('manual', send);
    expect(mode.waiting).toBe(false);
    mode.start('window');
    mode.schedule('a', send);
    vi.advanceTimersByTime(1800);
    mode.schedule('ab', send);
    vi.advanceTimersByTime(2499);
    expect(send).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(send).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(3000);
    expect(send).toHaveBeenCalledTimes(1);
  });

  it('counts idle time while waiting for the preceding response', () => {
    const mode = new DirectMode();
    const send = vi.fn();
    mode.start('window');
    const editedAt = performance.now();
    vi.advanceTimersByTime(750);
    mode.schedule('続き', send, editedAt);
    vi.advanceTimersByTime(1749);
    expect(send).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(send).toHaveBeenCalledTimes(1);
  });

  it('cancels pending work during composition and when stopped', () => {
    const mode = new DirectMode();
    const send = vi.fn();
    mode.start('a');
    mode.schedule('a', send);
    mode.composition(true);
    mode.schedule('変換', send);
    vi.advanceTimersByTime(3000);
    mode.composition(false);
    mode.schedule('確定', send);
    mode.stop();
    mode.start('b');
    vi.advanceTimersByTime(3000);
    expect(mode.matches('a')).toBe(false);
    expect(mode.matches('b')).toBe(true);
    expect(send).not.toHaveBeenCalled();
  });

  it('rejects tabs, line breaks, oversized input and detects transfers', () => {
    for (const value of ['a\rb', 'a\nb', 'a\tb', 'a\u2028b', 'a\u2029b', '🙂'.repeat(4097)]) {
      expect(directWarning(value)).toBeTruthy();
    }
    expect(directWarning('🙂'.repeat(4096))).toBe('');
    for (const type of ['insertFromDrop', 'insertFromPaste', 'insertFromPasteAsQuotation']) {
      expect(isTransfer(type)).toBe(true);
    }
    expect(isTransfer('insertText')).toBe(false);
  });
});
