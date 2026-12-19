#!/usr/bin/env node
// Generates crates/openscrcpy-core/locales/*.json from src/i18n/locales/*.ts.
//
// The TS locale files are plain object literals (no imports or expressions), so
// the object literal can be evaluated in a VM without a TypeScript toolchain.
// Keeping the generated JSON in the repository lets the Rust crate embed them
// with include_str! without requiring Node at build time.
//
// Pass --check to verify the committed JSON files are up to date without
// rewriting them (used by CI).

import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const srcDir = join(root, 'src', 'i18n', 'locales');
const outDir = join(root, 'crates', 'openscrcpy-core', 'locales');
const check = process.argv.includes('--check');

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

let drift = false;
for (const [file, locale] of Object.entries(files)) {
    const source = readFileSync(join(srcDir, file), 'utf8');
    const start = source.indexOf('{', source.indexOf('='));
    const end = source.lastIndexOf('};');
    if (start < 0 || end < 0) throw new Error(`Could not parse ${file}`);
    const literal = source.slice(start, end + 1);
    const value = vm.runInNewContext(`(${literal})`, Object.create(null), {
        timeout: 1000
    });
    const generated = JSON.stringify(value, null, 2) + '\n';
    const outPath = join(outDir, `${locale}.json`);
    if (check) {
        const current = existsSync(outPath) ? readFileSync(outPath, 'utf8') : '';
        if (current !== generated) {
            console.error(`Locale drift: ${outPath} is missing or out of date.`);
            drift = true;
        }
    } else {
        writeFileSync(outPath, generated);
    }
}

if (check) {
    if (drift) {
        console.error('Run `node scripts/extract-locales.mjs` to regenerate the locale files.');
        process.exit(1);
    }
    console.log(`All ${Object.keys(files).length} locale files are up to date.`);
} else {
    console.log(`Extracted ${Object.keys(files).length} locales to ${outDir}`);
}
