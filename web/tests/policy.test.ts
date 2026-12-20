import { describe, expect, it } from 'vitest';
import { warning } from '../src/policy';

describe('draft warnings', () => {
  it('counts UTF-8 bytes', () => {
    expect(warning('🙂'.repeat(4096), false)).toBe('');
    expect(warning('🙂'.repeat(4096) + 'x', true)).toContain('16 KiB');
  });

  it.each(['\r', '\n', '\u2028', '\u2029'])('warns on a line separator %j', sep => {
    expect(warning('a' + sep + 'b', false)).toContain('Copy only');
    expect(warning('a' + sep + 'b', true)).toBe('');
  });
});
