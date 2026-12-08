// Types for the Secret Scanner tool. These mirror `src-tauri/src/tools/secret_scanner/models.rs`.

/** How sure we are a finding is worth attention. */
export type Confidence = 'high' | 'medium' | 'low';

/** What kind of thing a finding is. */
export type Category = 'secret' | 'certificate' | 'deepLink';

/** One finding located in a file. */
export interface Finding {
  category: Category;
  /** Rule name, e.g. "AWS Access Key ID", "Certificate file", "Deep link scheme". */
  rule: string;
  /** Path relative to the scanned root (forward slashes). */
  file: string;
  line: number;
  column: number;
  /** Preview: masked for secrets, the file name for certificates, the scheme for deep links. */
  preview: string;
  /** Length of the matched token (0 for whole-file findings). */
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
