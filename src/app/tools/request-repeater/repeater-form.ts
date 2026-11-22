// Pure form logic for the Request Repeater (no Angular imports, easy to test).
import {
  HeaderPair,
  HeaderRow,
  HttpMethod,
  methodHasBody,
  MAX_BODY_BYTES,
  MAX_VALUES,
  PLACEHOLDER,
  RepeaterFormErrors,
  RepeaterFormOptions,
} from './request-repeater.models';

/** RFC 7230 `token`. */
export const HEADER_NAME_RE = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/;

/** Splits the textarea into raw lines (on `\n`, with every `\r` removed). */
export function splitLines(text: string): string[] {
  return text.split('\n').map((line) => line.replace(/\r/g, ''));
}

/** Same processing as the backend: split, strip `\r`, optionally trim, then optionally skip empty lines. */
export function processValues(text: string, trim: boolean, skipEmpty: boolean): string[] {
  let lines = splitLines(text);
  if (trim) {
    lines = lines.map((l) => l.trim());
  }
  if (skipEmpty) {
    lines = lines.filter((l) => l !== '');
  }
  return lines;
}

/** Header rows with a non-empty name, ready to send. */
export function effectiveHeaders(rows: ReadonlyArray<HeaderRow>): HeaderPair[] {
  return rows
    .filter((r) => r.name.trim() !== '')
    .map((r) => ({ name: r.name.trim(), value: r.value }));
}

function checkRange(
  value: number | null,
  min: number,
  max: number,
  label: string,
): string | undefined {
  if (value === null || !Number.isFinite(value) || !Number.isInteger(value) || value < min || value > max) {
    return `${label} must be between ${min.toLocaleString('en-US')} and ${max.toLocaleString('en-US')}`;
  }
  return undefined;
}

/**
 * Whether the values are used: [PLACEHOLDER] is in the URL template or, for methods with a body, in the body.
 * Without one, a run is a single request sent as written (same rule as the backend).
 */
export function usesValues(template: string, method: HttpMethod | undefined, body: string | undefined): boolean {
  return template.includes(PLACEHOLDER) || (methodHasBody(method) && (body ?? '').includes(PLACEHOLDER));
}

export const VALUES_REQUIRED = `Add at least one value: each one replaces ${PLACEHOLDER}`;

export interface RepeaterFormInput {
  template: string;
  /** GET when omitted. */
  method?: HttpMethod;
  /** Body template (ignored for GET, HEAD and OPTIONS). */
  body?: string;
  valueCount: number;
  options: RepeaterFormOptions;
  headers: ReadonlyArray<HeaderRow>;
}

/** Validation rules of spec §7.4 (except "a run is already in progress", handled by the service). */
export function validateRepeaterForm(input: RepeaterFormInput): RepeaterFormErrors {
  const errors: RepeaterFormErrors = { headers: {} };

  const template = input.template.trim();
  const hasBody = methodHasBody(input.method);
  const body = hasBody ? (input.body ?? '') : '';
  if (template === '') {
    errors.template = 'URL template is required';
  } else {
    const sample = template.split(PLACEHOLDER).join('x');
    let ok = false;
    try {
      const u = new URL(sample);
      ok = (u.protocol === 'http:' || u.protocol === 'https:') && u.hostname !== '';
    } catch {
      ok = false;
    }
    if (!ok) {
      errors.template = 'URL template must be an absolute http:// or https:// URL';
    }
  }
  if (hasBody && new TextEncoder().encode(body).length > MAX_BODY_BYTES) {
    errors.body = 'Request body must be at most 1 MiB';
  }

  // Values only matter when there is a placeholder; otherwise they are ignored.
  if (usesValues(template, input.method, body)) {
    if (input.valueCount === 0) {
      errors.values = VALUES_REQUIRED;
    } else if (input.valueCount > MAX_VALUES) {
      errors.values = 'Maximum 1,000 values per run';
    }
  }

  const o = input.options;
  const c = checkRange(o.concurrency, 1, 50, 'Concurrency');
  if (c) errors.concurrency = c;
  const d = checkRange(o.delayMs, 0, 60000, 'Delay');
  if (d) errors.delayMs = d;
  const t = checkRange(o.timeoutSecs, 1, 300, 'Timeout');
  if (t) errors.timeoutSecs = t;

  for (const row of input.headers) {
    const name = row.name.trim();
    if (name === '') {
      continue; // rows with an empty name are ignored
    }
    if (!HEADER_NAME_RE.test(name)) {
      errors.headers[row.id] = 'Invalid header name';
    } else if (/[\r\n]/.test(row.value)) {
      errors.headers[row.id] = 'Header value must not contain CR or LF';
    }
  }

  return errors;
}

export function hasErrors(errors: RepeaterFormErrors): boolean {
  return (
    errors.template !== undefined ||
    errors.body !== undefined ||
    errors.values !== undefined ||
    errors.concurrency !== undefined ||
    errors.delayMs !== undefined ||
    errors.timeoutSecs !== undefined ||
    Object.keys(errors.headers).length > 0
  );
}
