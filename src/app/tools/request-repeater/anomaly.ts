import { RepeaterResult } from './request-repeater.models';

type AnomalyResult = Pick<RepeaterResult, 'status' | 'sizeBytes' | 'error' | 'cancelled'>;

export interface AnomalyRow {
  index: number;
  result?: AnomalyResult | null;
}

/** Minimum number of finished (non-cancelled) rows before anything is flagged. */
export const MIN_ROWS_FOR_ANOMALIES = 3;

/** Allowed relative deviation from the median size. */
export const SIZE_TOLERANCE = 0.05;

/** Most frequent status; ties go to the lowest code. Null when no row has a status. */
export function modeStatus(results: ReadonlyArray<AnomalyResult>): number | null {
  const counts = new Map<number, number>();
  for (const r of results) {
    if (r.status !== null && r.status !== undefined) {
      counts.set(r.status, (counts.get(r.status) ?? 0) + 1);
    }
  }
  let mode: number | null = null;
  let best = 0;
  for (const [code, count] of counts) {
    if (count > best || (count === best && mode !== null && code < mode)) {
      mode = code;
      best = count;
    }
  }
  return mode;
}

/** Median of a list of numbers (average of the two middle values for an even count). Null when empty. */
export function median(values: ReadonlyArray<number>): number | null {
  if (values.length === 0) {
    return null;
  }
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

/**
 * Spec §7.7. Returns the set of row indexes considered anomalous.
 * - Only finished, non-cancelled rows are considered.
 * - Nothing is flagged until at least 3 such rows exist.
 * - A row is anomalous if it has an error, its status differs from the mode status,
 *   or its size deviates more than 5% from the median size of the mode-status rows
 *   (when that median is 0, any non-zero size is anomalous).
 */
export function computeAnomalies(rows: ReadonlyArray<AnomalyRow>): Set<number> {
  const anomalies = new Set<number>();

  const finished: Array<{ index: number; result: AnomalyResult }> = [];
  for (const row of rows) {
    if (row.result && !row.result.cancelled) {
      finished.push({ index: row.index, result: row.result });
    }
  }
  if (finished.length < MIN_ROWS_FOR_ANOMALIES) {
    return anomalies;
  }

  const mode = modeStatus(finished.map((f) => f.result));
  const sizes: number[] = [];
  if (mode !== null) {
    for (const f of finished) {
      if (f.result.status === mode && f.result.sizeBytes !== null && f.result.sizeBytes !== undefined) {
        sizes.push(f.result.sizeBytes);
      }
    }
  }
  const medianSize = median(sizes);

  for (const { index, result } of finished) {
    if (result.error !== null && result.error !== undefined) {
      anomalies.add(index);
      continue;
    }
    if ((result.status ?? null) !== mode) {
      anomalies.add(index);
      continue;
    }
    const size = result.sizeBytes;
    if (medianSize !== null && size !== null && size !== undefined) {
      const deviates =
        medianSize === 0 ? size !== 0 : Math.abs(size - medianSize) > SIZE_TOLERANCE * medianSize;
      if (deviates) {
        anomalies.add(index);
      }
    }
  }

  return anomalies;
}
