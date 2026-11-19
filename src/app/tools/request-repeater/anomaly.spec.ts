import { AnomalyRow, computeAnomalies, median, modeStatus } from './anomaly';

interface RowSpec {
  status?: number | null;
  size?: number | null;
  error?: string | null;
  cancelled?: boolean;
}

function row(index: number, p: RowSpec | null): AnomalyRow {
  if (p === null) {
    return { index, result: null };
  }
  return {
    index,
    result: {
      status: p.status === undefined ? 200 : p.status,
      sizeBytes: p.size === undefined ? 100 : p.size,
      error: p.error ?? null,
      cancelled: p.cancelled ?? false,
    },
  };
}

function ok(index: number, status = 200, size: number | null = 100): AnomalyRow {
  return row(index, { status, size });
}

describe('computeAnomalies', () => {
  it('returns nothing for an empty list', () => {
    expect(computeAnomalies([]).size).toBe(0);
  });

  it('does not flag anything with fewer than 3 finished rows', () => {
    const rows = [ok(0, 200), row(1, { status: null, size: null, error: 'boom' })];
    expect(computeAnomalies(rows).size).toBe(0);
  });

  it('ignores pending rows (no result) when counting finished rows', () => {
    const rows = [ok(0, 200), ok(1, 404), row(2, null), row(3, null)];
    expect(computeAnomalies(rows).size).toBe(0);
  });

  it('ignores cancelled rows, including for the 3-row minimum', () => {
    const cancelled = (i: number) =>
      row(i, { status: null, size: null, error: 'cancelled', cancelled: true });
    const rows = [ok(0), ok(1, 500), cancelled(2), cancelled(3)];
    expect(computeAnomalies(rows).size).toBe(0);

    const rows2 = [ok(0), ok(1), ok(2, 500), cancelled(3)];
    expect([...computeAnomalies(rows2)]).toEqual([2]);
  });

  it('flags nothing when all rows are identical', () => {
    const rows = [ok(0), ok(1), ok(2), ok(3)];
    expect(computeAnomalies(rows).size).toBe(0);
  });

  it('flags rows with an error', () => {
    const rows = [ok(0), ok(1), ok(2), row(3, { status: null, size: null, error: 'connection refused' })];
    expect([...computeAnomalies(rows)]).toEqual([3]);
  });

  it('flags rows whose status differs from the mode status', () => {
    const rows = [ok(0, 200), ok(1, 404), ok(2, 200), ok(3, 500)];
    const set = computeAnomalies(rows);
    expect(set.has(1)).toBeTrue();
    expect(set.has(3)).toBeTrue();
    expect(set.has(0)).toBeFalse();
    expect(set.has(2)).toBeFalse();
  });

  it('breaks mode ties by choosing the lowest status code', () => {
    // 404 x2 and 200 x2 -> mode is 200, so both 404 rows are anomalies.
    const rows = [ok(0, 404), ok(1, 200), ok(2, 404), ok(3, 200)];
    expect([...computeAnomalies(rows)].sort()).toEqual([0, 2]);
    expect(modeStatus(rows.map((r) => r.result!))).toBe(200);
  });

  it('flags sizes deviating more than 5% from the median', () => {
    const rows = [ok(0, 200, 1000), ok(1, 200, 1000), ok(2, 200, 1060), ok(3, 200, 940)];
    expect([...computeAnomalies(rows)].sort()).toEqual([2, 3]);
  });

  it('does not flag sizes exactly at the 5% boundary', () => {
    const rows = [ok(0, 200, 1000), ok(1, 200, 1000), ok(2, 200, 1050), ok(3, 200, 950), ok(4, 200, 1000)];
    expect(computeAnomalies(rows).size).toBe(0);
  });

  it('uses the average of the two middle values for an even count', () => {
    expect(median([1, 2, 3, 4])).toBe(2.5);
    expect(median([5, 1, 3])).toBe(3);
    expect(median([])).toBeNull();
    // sizes 100,100,200,200 -> median 150: every row deviates by 33%
    const rows = [ok(0, 200, 100), ok(1, 200, 200), ok(2, 200, 100), ok(3, 200, 200)];
    expect(computeAnomalies(rows).size).toBe(4);
  });

  it('computes the median only from rows with the mode status', () => {
    // mode 200 sizes [100, 100, 104] -> median 100; the 404 row (size 5000) is flagged for status only.
    const rows = [ok(0, 200, 100), ok(1, 200, 104), ok(2, 404, 5000), ok(3, 200, 100)];
    expect([...computeAnomalies(rows)]).toEqual([2]);
  });

  it('when the median size is 0, flags any non-zero size', () => {
    const rows = [ok(0, 204, 0), ok(1, 204, 0), ok(2, 204, 1), ok(3, 204, 0)];
    expect([...computeAnomalies(rows)]).toEqual([2]);
  });

  it('when the median size is 0, does not flag zero sizes', () => {
    const rows = [ok(0, 204, 0), ok(1, 204, 0), ok(2, 204, 0)];
    expect(computeAnomalies(rows).size).toBe(0);
  });

  it('skips the size check for rows with an unknown size', () => {
    const rows = [ok(0, 200, 100), ok(1, 200, 100), ok(2, 200, null), ok(3, 200, 100)];
    expect(computeAnomalies(rows).size).toBe(0);
  });

  it('flags every row when all of them are errors', () => {
    const err = (i: number) => row(i, { status: null, size: null, error: 'timeout' });
    const rows = [err(0), err(1), err(2)];
    expect([...computeAnomalies(rows)].sort()).toEqual([0, 1, 2]);
  });

  it('works with out-of-order indexes', () => {
    const rows = [ok(7, 200), ok(2, 500), ok(5, 200), ok(1, 200)];
    expect([...computeAnomalies(rows)]).toEqual([2]);
  });
});
