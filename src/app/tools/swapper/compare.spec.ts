import { CapturedBody } from '../proxy/proxy.models';
import { compareResults } from './compare';
import { SwapperResult } from './swapper.models';

export function result(status: number | null, text: string | null = 'ok', size = text?.length ?? 0): SwapperResult {
  const body: CapturedBody = { sizeBytes: size, text, isBinary: false, truncated: false, decodedFrom: null, decodeError: null };
  return {
    response: status === null ? null : { status, headers: [], body, durationMs: 5 },
    finalUrl: status === null ? null : 'https://a.test/',
    error: status === null ? 'connection refused' : null,
    sentHeaders: [],
    durationMs: 5,
  };
}

describe('compareResults', () => {
  it('reports failures', () => {
    expect(compareResults(result(null), result(200)).text).toContain('The base request failed');
    expect(compareResults(result(200), result(null)).text).toContain('The swapped request failed');
    expect(compareResults(result(null), result(null)).severity).toBe('error');
  });

  it('compares status, then bodies', () => {
    expect(compareResults(result(200), result(403))).toEqual({
      severity: 'warn',
      text: 'Status differs: 200 (base) vs 403 (swapped).',
    });
    expect(compareResults(result(200, 'same'), result(200, 'same')).severity).toBe('info');
    const diff = compareResults(result(200, 'alice data'), result(200, 'bob'));
    expect(diff.severity).toBe('success');
    expect(diff.text).toContain('10 B (base) vs 3 B (swapped)');
  });
});
