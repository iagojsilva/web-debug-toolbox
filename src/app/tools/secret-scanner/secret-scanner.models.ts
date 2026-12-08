// Types for the Secret Scanner tool. These mirror `src-tauri/src/tools/secret_scanner/models.rs`.

/** How sure we are a finding is a real secret. */
export type Confidence = 'high' | 'medium';

/** One suspected secret located in a file. */
export interface Finding {
  /** Rule name, e.g. "AWS Access Key ID" or 'High-entropy string near "token"'. */
  rule: string;
  /** Path relative to the scanned root (forward slashes). */
  file: string;
  line: number;
  column: number;
  /** Masked preview of the match — never the full secret. */
  preview: string;
  /** Length of the matched token. */
  length: number;
  confidence: Confidence;
}

/** The result of scanning a folder. */
export interface ScanResult {
  root: string;
  filesScanned: number;
  filesSkipped: number;
  findings: Finding[];
  /** True if scanning stopped early at a cap. */
  truncated: boolean;
}
