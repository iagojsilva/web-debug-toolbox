#!/usr/bin/env node
// Scaffold a new tool for Web Debug Toolbox.
// Usage: pnpm new-tool <kebab-name> [--native]
//   - creates src/app/tools/<name>/ (component, service, models)
//   - registers it in src/app/core/tool-registry.ts
//   - with --native: creates src-tauri/src/tools/<snake_name>/mod.rs with an example
//     command and registers it in tools/mod.rs and lib.rs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const NAME_RE = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;

const MARKERS = {
  registry: '// @tool-registry-end',
  modules: '// @tool-modules-end',
  commands: '// @commands-end',
};

function fail(msg) {
  console.error(`new-tool: ${msg}`);
  process.exit(1);
}

export function parseArgs(argv) {
  const args = argv.filter((a) => !a.startsWith('--'));
  const flags = new Set(argv.filter((a) => a.startsWith('--')));
  for (const f of flags) {
    if (f !== '--native') fail(`unknown flag ${f}`);
  }
  if (args.length !== 1) fail('usage: pnpm new-tool <kebab-name> [--native]');
  return { name: args[0], native: flags.has('--native') };
}

export function names(kebab) {
  const parts = kebab.split('-');
  const pascal = parts.map((p) => p[0].toUpperCase() + p.slice(1)).join('');
  return {
    kebab,
    snake: parts.join('_'),
    pascal,
    title: parts.map((p) => p[0].toUpperCase() + p.slice(1)).join(' '),
  };
}

/** Insert `text` (one or more full lines) right above the line containing `marker`,
 *  reusing the marker line's indentation. */
export function insertAboveMarker(source, marker, linesToInsert) {
  const lines = source.split('\n');
  const idx = lines.findIndex((l) => l.includes(marker));
  if (idx === -1) return null;
  const indent = lines[idx].match(/^\s*/)[0];
  const block = linesToInsert.map((l) => (l.length ? indent + l : l));
  lines.splice(idx, 0, ...block);
  return lines.join('\n');
}

function componentTs(n) {
  return `import { ChangeDetectionStrategy, Component, inject } from '@angular/core';
import { ${n.pascal}Service } from './${n.kebab}.service';

@Component({
  selector: 'app-${n.kebab}',
  standalone: true,
  imports: [],
  templateUrl: './${n.kebab}.component.html',
  styleUrl: './${n.kebab}.component.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ${n.pascal}Component {
  protected readonly state = inject(${n.pascal}Service);
}
`;
}

function componentHtml(n) {
  return `<section class="tool">
  <header class="tool-header">
    <h1>${n.title}</h1>
    <p>TODO</p>
  </header>

  <p>TODO: build the ${n.title} tool. ({{ state.example() }})</p>
</section>
`;
}

function componentScss() {
  return `:host {
  display: block;
  height: 100%;
}

.tool {
  padding: 1rem 1.5rem;
}
`;
}

function serviceTs(n, native) {
  const nativeImports = native ? `import { TauriService } from '../../core/tauri.service';\n` : '';
  const nativeBody = native
    ? `
  private readonly tauri = inject(TauriService);

  /** Example call into the Rust side created by the scaffold script. */
  async ping(): Promise<string> {
    const res = await this.tauri.invoke<string>('${n.snake}_ping');
    this.example.set(res);
    return res;
  }
`
    : '';
  const coreImports = native ? 'Injectable, inject, signal' : 'Injectable, signal';
  return `import { ${coreImports} } from '@angular/core';
${nativeImports}
/** State for the ${n.title} tool. Root-provided so it survives navigation. */
@Injectable({ providedIn: 'root' })
export class ${n.pascal}Service {
  readonly example = signal('hello from ${n.kebab}');
${nativeBody}}
`;
}

function modelsTs(n) {
  return `// Types for the ${n.title} tool.
export interface ${n.pascal}State {
  example: string;
}
`;
}

function rustMod(n) {
  return `//! ${n.title} tool — native commands.
use crate::error::AppError;

/// Example command created by the scaffold script.
#[tauri::command]
pub fn ${n.snake}_ping() -> Result<String, AppError> {
    Ok("pong".to_string())
}

// Tests live in their own file (project rule, see CLAUDE.md).
#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
`;
}

function rustModTests(n) {
  return `//! Unit tests for \`mod.rs\`.
//!
//! Project rule: tests live in their own \`<file>_tests.rs\` file, never inline. See CLAUDE.md.

use super::*;

#[test]
fn ping_returns_pong() {
    assert_eq!(${n.snake}_ping().ok().as_deref(), Some("pong"));
}
`;
}

function registryEntry(n) {
  return [
    '{',
    `  id: '${n.kebab}',`,
    `  name: '${n.title}',`,
    `  description: 'TODO',`,
    `  icon: 'pi pi-wrench',`,
    `  keywords: [],`,
    `  loadComponent: () =>`,
    `    import('../tools/${n.kebab}/${n.kebab}.component').then((m) => m.${n.pascal}Component),`,
    '},',
  ];
}

function main() {
  const { name, native } = parseArgs(process.argv.slice(2));
  if (!NAME_RE.test(name)) {
    fail(`invalid name "${name}": use kebab-case, starting with a letter (e.g. jwt-decoder)`);
  }
  const n = names(name);

  const toolDir = path.join(ROOT, 'src/app/tools', n.kebab);
  const registryPath = path.join(ROOT, 'src/app/core/tool-registry.ts');
  const rustDir = path.join(ROOT, 'src-tauri/src/tools', n.snake);
  const rustModsPath = path.join(ROOT, 'src-tauri/src/tools/mod.rs');
  const libPath = path.join(ROOT, 'src-tauri/src/lib.rs');

  if (fs.existsSync(toolDir)) fail(`${path.relative(ROOT, toolDir)} already exists`);
  if (native && fs.existsSync(rustDir)) fail(`${path.relative(ROOT, rustDir)} already exists`);

  // Prepare all edits first so we fail before writing anything.
  const registrySrc = fs.readFileSync(registryPath, 'utf8');
  if (registrySrc.includes(`id: '${n.kebab}'`)) fail(`tool id '${n.kebab}' already registered`);
  const newRegistry = insertAboveMarker(registrySrc, MARKERS.registry, registryEntry(n));
  if (newRegistry === null) fail(`marker "${MARKERS.registry}" not found in ${registryPath}`);

  let newMods = null;
  let newLib = null;
  if (native) {
    newMods = insertAboveMarker(fs.readFileSync(rustModsPath, 'utf8'), MARKERS.modules, [
      `pub mod ${n.snake};`,
    ]);
    if (newMods === null) fail(`marker "${MARKERS.modules}" not found in ${rustModsPath}`);
    newLib = insertAboveMarker(fs.readFileSync(libPath, 'utf8'), MARKERS.commands, [
      `tools::${n.snake}::${n.snake}_ping,`,
    ]);
    if (newLib === null) fail(`marker "${MARKERS.commands}" not found in ${libPath}`);
  }

  const created = [];
  const write = (p, content) => {
    fs.mkdirSync(path.dirname(p), { recursive: true });
    fs.writeFileSync(p, content);
    created.push(path.relative(ROOT, p));
  };

  write(path.join(toolDir, `${n.kebab}.component.ts`), componentTs(n));
  write(path.join(toolDir, `${n.kebab}.component.html`), componentHtml(n));
  write(path.join(toolDir, `${n.kebab}.component.scss`), componentScss());
  write(path.join(toolDir, `${n.kebab}.service.ts`), serviceTs(n, native));
  write(path.join(toolDir, `${n.kebab}.models.ts`), modelsTs(n));
  fs.writeFileSync(registryPath, newRegistry);
  const modified = [path.relative(ROOT, registryPath)];

  if (native) {
    write(path.join(rustDir, 'mod.rs'), rustMod(n));
    write(path.join(rustDir, 'mod_tests.rs'), rustModTests(n));
    fs.writeFileSync(rustModsPath, newMods);
    fs.writeFileSync(libPath, newLib);
    modified.push(path.relative(ROOT, rustModsPath), path.relative(ROOT, libPath));
  }

  console.log(`Created tool "${n.title}" (${n.kebab})\n`);
  console.log('New files:');
  for (const f of created) console.log(`  + ${f}`);
  console.log('Updated:');
  for (const f of modified) console.log(`  ~ ${f}`);
  console.log(`
Next steps:
  1. Fill in description, icon and keywords in src/app/core/tool-registry.ts
  2. Build the UI in src/app/tools/${n.kebab}/`);
  if (native) {
    console.log(`  3. Replace the example command in src-tauri/src/tools/${n.snake}/mod.rs
     (keep lib.rs generate_handler! in sync when you add/rename commands)
  4. If the tool needs a Tauri plugin, add its permission to src-tauri/capabilities/default.json`);
  }
  console.log('\nRun `pnpm tauri dev` to see it in the sidebar.');
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main();
}
