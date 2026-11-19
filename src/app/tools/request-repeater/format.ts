// Small pure display helpers for the Request Repeater.
import { RepeaterResult } from './request-repeater.models';

export type TagSeverity = 'success' | 'info' | 'warn' | 'danger' | 'secondary' | 'contrast';

/** Human-readable size: B below 1 KiB, then KB / MB with one decimal (1024-based). */
export function formatSize(bytes: number | null | undefined, truncated = false): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes)) {
    return '';
  }
  let text: string;
  if (bytes < 1024) {
    text = `${bytes} B`;
  } else if (bytes < 1024 * 1024) {
    text = `${(bytes / 1024).toFixed(1)} KB`;
  } else {
    text = `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
  return truncated ? `${text}+` : text;
}

/** Content-Type without parameters (the part before `;`). */
export function mediaType(contentType: string | null | undefined): string {
  if (!contentType) {
    return '';
  }
  return contentType.split(';')[0].trim();
}

/** Tag text for a finished result: the status code, "CANCELLED" or "ERR". */
export function statusLabel(result: Pick<RepeaterResult, 'status' | 'cancelled'>): string {
  if (result.cancelled) {
    return 'CANCELLED';
  }
  if (result.status === null) {
    return 'ERR';
  }
  return String(result.status);
}

/** 2xx success, 3xx info, 4xx warn, 5xx danger, error/cancelled secondary. */
export function statusSeverity(result: Pick<RepeaterResult, 'status' | 'cancelled'>): TagSeverity {
  const s = result.status;
  if (result.cancelled || s === null) {
    return 'secondary';
  }
  if (s >= 200 && s < 300) return 'success';
  if (s >= 300 && s < 400) return 'info';
  if (s >= 400 && s < 500) return 'warn';
  if (s >= 500 && s < 600) return 'danger';
  return 'secondary'; // 1xx or non-standard codes
}

/** Formats a duration in ms, switching to seconds above 10 s. */
export function formatElapsed(ms: number): string {
  if (ms < 10_000) {
    return `${ms} ms`;
  }
  return `${(ms / 1000).toFixed(1)} s`;
}
