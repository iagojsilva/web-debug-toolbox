import { toAppError } from './app-error';

describe('toAppError', () => {
  it('passes through serialized AppError objects', () => {
    expect(toAppError({ kind: 'validation', message: 'bad' })).toEqual({ kind: 'validation', message: 'bad' });
  });

  it('maps unknown kinds to internal', () => {
    expect(toAppError({ kind: 'weird', message: 'x' })).toEqual({ kind: 'internal', message: 'x' });
  });

  it('wraps strings and Errors', () => {
    expect(toAppError('boom')).toEqual({ kind: 'internal', message: 'boom' });
    expect(toAppError(new Error('oops'))).toEqual({ kind: 'internal', message: 'oops' });
  });

  it('handles null/undefined', () => {
    expect(toAppError(undefined).kind).toBe('internal');
    expect(toAppError(null).message).toBe('null');
  });
});
