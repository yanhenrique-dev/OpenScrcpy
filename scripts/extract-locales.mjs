#!/usr/bin/env node
// Generates crates/openscrcpy-core/locales/*.json from src/i18n/locales/*.ts.
//
// The TS locale files are plain object literals (no imports or expressions), so
// the object literal can be evaluated in a VM without a TypeScript toolchain.
// Keeping the generated JSON in the repository lets the Rust crate embed them
// with include_str! without requiring Node at build time.

import { readFileSync, writeFileSync, readdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const srcDir = join(root, 'src', 'i18n', 'locales');
const outDir = join(root, 'crates', 'openscrcpy-core', 'locales');

const files = {
    'en.ts': 'en',
    'fr.ts': 'fr',
    'pt-BR.ts': 'pt-BR',
    'zh-CN.ts': 'zh-CN',
    'zh-TW.ts': 'zh-TW',
    'ru.ts': 'ru',
    'id.ts': 'id',
    'ar.ts': 'ar'
};

for (const [file, locale] of Object.entries(files)) {
    const source = readFileSync(join(srcDir, file), 'utf8');
    const start = source.indexOf('{', source.indexOf('='));
    const end = source.lastIndexOf('};');
    if (start < 0 || end < 0) throw new Error(`Could not parse ${file}`);
    const literal = source.slice(start, end + 1);
    const value = vm.runInNewContext(`(${literal})`, Object.create(null), {
        timeout: 1000
    });
    writeFileSync(join(outDir, `${locale}.json`), JSON.stringify(value, null, 2) + '\n');
}

console.log(`Extracted ${Object.keys(files).length} locales to ${outDir}`);
