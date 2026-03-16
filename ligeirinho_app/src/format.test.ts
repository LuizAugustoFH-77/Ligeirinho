import { describe, expect, it } from 'vitest';
import { diagnosticLabel, fmt, fmtDurationMs, fmtEtaSeconds } from './format';

describe('format helpers', () => {
  it('formats bytes and durations', () => {
    expect(fmt(0)).toBe('0 B');
    expect(fmt(1024)).toBe('1.0 KB');
    expect(fmtDurationMs(950)).toBe('950 ms');
    expect(fmtDurationMs(61_000)).toBe('1m 1s');
  });

  it('formats eta and diagnostics', () => {
    expect(fmtEtaSeconds(75)).toBe('1m 15s');
    expect(fmtEtaSeconds(null)).toBe('');
    expect(diagnosticLabel('metadata-pending')).toBe('Metadata pendente');
    expect(diagnosticLabel(null)).toBe('');
  });
});
