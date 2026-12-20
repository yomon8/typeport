export function tooLarge(text: string): boolean {
  return new TextEncoder().encode(text).length > 16384;
}

export function warning(text: string, multiline: boolean): string {
  if (tooLarge(text)) return 'Text exceeds the 16 KiB UTF-8 limit.';
  if (!multiline && /[\r\n\u2028\u2029]/u.test(text)) return messages.multiline;
  return '';
}

export const messages: Record<string, string> = {
  pair_failed: 'Invalid or expired code. Check the code or request a new one.',
  unauthorized: 'Pair with your PC again.',
  storage: 'Could not save the pairing on your PC.',
  invalid_input: 'Check the text length and remove unsupported control characters.',
  target_changed: 'Paste canceled. The active window changed.',
  multiline: 'Use Copy only for multiple lines in this app.',
  clipboard_busy: 'The PC clipboard is busy. Try again shortly.',
  clipboard_failed: 'Could not update the PC clipboard.',
  clipboard_changed: 'Paste canceled. The PC clipboard changed.',
  modifiers: 'Release the modifier keys on your PC and try again.',
  dispatch_failed: 'Could not send the paste shortcut. Check your PC.',
  busy: 'The PC is busy. Try again shortly.',
  paste_dispatched: 'Paste shortcut sent. Check your PC.',
  clipboard_written: 'Copied to the PC clipboard.',
  mock_clipboard: 'Test complete. Nothing was copied.',
  mock_paste: 'Test complete. No text was pasted.',
};
