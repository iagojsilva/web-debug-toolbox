import { formatElapsed, formatSize, mediaType, statusLabel, statusSeverity } from './format';

describe('format helpers', () => {
  describe('formatSize', () => {
    it('formats bytes, KB and MB', () => {
      expect(formatSize(0)).toBe('0 B');
      expect(formatSize(1023)).toBe('1023 B');
      expect(formatSize(1024)).toBe('1.0 KB');
      expect(formatSize(1536)).toBe('1.5 KB');
      expect(formatSize(1024 * 1024)).toBe('1.0 MB');
      expect(formatSize(5 * 1024 * 1024 + 512 * 1024)).toBe('5.5 MB');
    });

    it('adds a "+" suffix when truncated', () => {
      expect(formatSize(2 * 1024 * 1024, true)).toBe('2.0 MB+');
    });

    it('returns an empty string for unknown sizes', () => {
      expect(formatSize(null)).toBe('');
      expect(formatSize(undefined)).toBe('');
    });
  });

  it('mediaType strips parameters', () => {
    expect(mediaType('application/json; charset=utf-8')).toBe('application/json');
    expect(mediaType('text/html')).toBe('text/html');
    expect(mediaType(null)).toBe('');
  });

  it('statusLabel shows code, ERR or CANCELLED', () => {
    expect(statusLabel({ status: 200, cancelled: false })).toBe('200');
    expect(statusLabel({ status: null, cancelled: false })).toBe('ERR');
    expect(statusLabel({ status: null, cancelled: true })).toBe('CANCELLED');
  });

  it('statusSeverity maps status classes', () => {
    expect(statusSeverity({ status: 204, cancelled: false })).toBe('success');
    expect(statusSeverity({ status: 301, cancelled: false })).toBe('info');
    expect(statusSeverity({ status: 404, cancelled: false })).toBe('warn');
    expect(statusSeverity({ status: 503, cancelled: false })).toBe('danger');
    expect(statusSeverity({ status: null, cancelled: false })).toBe('secondary');
    expect(statusSeverity({ status: null, cancelled: true })).toBe('secondary');
  });

  it('formatElapsed uses ms below 10 s', () => {
    expect(formatElapsed(950)).toBe('950 ms');
    expect(formatElapsed(12_345)).toBe('12.3 s');
  });
});
