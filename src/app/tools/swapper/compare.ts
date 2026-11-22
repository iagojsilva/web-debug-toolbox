// One-line verdict comparing the base and swapped responses. Pure. Tests: compare.spec.ts.
import { formatSize } from '../request-repeater/format';
import { SwapperResult } from './swapper.models';

export interface Comparison {
  severity: 'success' | 'warn' | 'info' | 'error';
  text: string;
}

export function compareResults(base: SwapperResult, swapped: SwapperResult): Comparison {
  const a = base.response;
  const b = swapped.response;
  if (!a || !b) {
    const which = !a && !b ? 'Both requests' : !a ? 'The base request' : 'The swapped request';
    return { severity: 'error', text: `${which} failed, nothing to compare.` };
  }
  if (a.status !== b.status) {
    return { severity: 'warn', text: `Status differs: ${a.status} (base) vs ${b.status} (swapped).` };
  }
  const sameBody =
    a.body.sizeBytes === b.body.sizeBytes && a.body.text === b.body.text && a.body.isBinary === b.body.isBinary;
  if (sameBody) {
    return {
      severity: 'info',
      text: `Same status (${a.status}) and identical bodies: the swap made no visible difference.`,
    };
  }
  return {
    severity: 'success',
    text: `Same status (${a.status}), different bodies: ${formatSize(a.body.sizeBytes)} (base) vs ${formatSize(b.body.sizeBytes)} (swapped).`,
  };
}
