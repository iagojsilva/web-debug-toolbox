# Web Debug Toolbox — notes for Claude

Tauri 2 (Rust) + Angular 20 + PrimeNG desktop app. `spec.md` is the source of truth for behaviour; `README.md` covers setup.

## Rule: tests always live in their own files (never inline)

Decided by the project owner on 2026-11-18. Do not undo this, and apply it to every new file, including code produced by `scripts/new-tool.mjs`.

- **Rust:** no `mod tests { ... }` blocks inside source files. Put tests for `foo.rs` in a sibling `foo_tests.rs`, and add only this at the bottom of `foo.rs`:
  ```rust
  #[cfg(test)]
  #[path = "foo_tests.rs"]
  mod tests;
  ```
  Tests for a `mod.rs` go in `mod_tests.rs`. The test file starts with `use super::*;`, so private items are still reachable.
  Integration tests stay in `src-tauri/tests/`.
- **Angular/TypeScript:** tests for `foo.ts` go in `foo.spec.ts` next to it. Never put `describe`/`it` in a non-spec file.

## Commands

```bash
pnpm test                       # Angular (Karma, ChromeHeadless; set CHROME_BIN=$(which google-chrome) if needed)
cd src-tauri && cargo test      # Rust unit + wiremock integration tests
pnpm build                      # frontend build (needed once before cargo test on a fresh checkout)
pnpm tauri dev                  # run the app
```

Both test suites must pass before committing.
