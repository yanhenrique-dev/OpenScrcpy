import { readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { describe, expect, it } from 'vitest';

function read(relative: string): string {
    return readFileSync(path.resolve(process.cwd(), relative), 'utf8');
}

function flatten(value: Record<string, unknown>, prefix = ''): Map<string, string> {
    const out = new Map<string, string>();
    for (const [key, entry] of Object.entries(value)) {
        const full = prefix ? `${prefix}.${key}` : key;
        if (entry && typeof entry === 'object' && !Array.isArray(entry)) {
            for (const nested of flatten(entry as Record<string, unknown>, full)) {
                out.set(nested[0], nested[1]);
            }
        } else {
            out.set(full, String(entry));
        }
    }
    return out;
}

function placeholders(value: string): string[] {
    return [...value.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort();
}

const LOCALE_FILES: Record<string, string> = {
    'en.ts': 'en',
    'fr.ts': 'fr',
    'pt-BR.ts': 'pt-BR',
    'zh-CN.ts': 'zh-CN',
    'zh-TW.ts': 'zh-TW',
    'ru.ts': 'ru',
    'id.ts': 'id',
    'ar.ts': 'ar',
};

function tsLocale(file: string): Record<string, unknown> {
    const source = read(`src/i18n/locales/${file}`);
    const start = source.indexOf('{', source.indexOf('='));
    const end = source.lastIndexOf('};');
    if (start < 0 || end < 0) throw new Error(`Could not parse ${file}`);
    return vm.runInNewContext(`(${source.slice(start, end + 1)})`, Object.create(null), {
        timeout: 1000,
    }) as Record<string, unknown>;
}

function rustFiles(dir: string): string[] {
    const out: string[] = [];
    for (const entry of readdirSync(path.resolve(process.cwd(), dir), { withFileTypes: true })) {
        const relative = `${dir}/${entry.name}`;
        if (entry.isDirectory()) out.push(...rustFiles(relative));
        else if (entry.name.endsWith('.rs')) out.push(relative);
    }
    return out;
}

function rustConfigFields(relative: string): string[] {
    const source = read(relative);
    const body = source.match(/pub struct ScrcpyConfig \{([\s\S]*?)\n\}/)?.[1] ?? '';
    return [...body.matchAll(/^\s*pub (\w+):/gm)].map((match) => match[1]).sort();
}

describe('GPUI ↔ Tauri parity guards', () => {
    it('keeps the core config struct aligned with the Tauri reference', () => {
        const core = rustConfigFields('crates/openscrcpy-core/src/config.rs');
        const tauriSource = read('src-tauri/src/commands.rs');
        const tauriBody =
            tauriSource.match(/pub struct ScrcpyConfig \{([\s\S]*?)\n\}/)?.[1] ?? '';
        const tauri = [...tauriBody.matchAll(/^\s*(\w+): Option</gm)]
            .map((match) => match[1])
            .concat(
                [...tauriBody.matchAll(/^\s*(\w+): (?!Option<)(\w+),/gm)].map(
                    (match) => match[1],
                ),
            )
            .sort();

        expect(core.length).toBeGreaterThanOrEqual(49);
        // Every backend field in the Tauri reference must exist in core. The
        // two remaining fields are UI-only preferences that Tauri's serde
        // struct intentionally ignores but GPUI persists in the full config.
        expect(core).toEqual(expect.arrayContaining(tauri));
        expect(core.filter((field) => !tauri.includes(field))).toEqual([
            'aspect_ratio_lock',
            'remember_window_position',
        ]);
    });

    it('keeps generated Rust locale files identical to the TypeScript sources', () => {
        for (const [file, locale] of Object.entries(LOCALE_FILES)) {
            const generated = JSON.parse(read(`crates/openscrcpy-core/locales/${locale}.json`));
            expect(generated, `${locale}.json is stale; run node scripts/extract-locales.mjs`).toEqual(
                tsLocale(file),
            );
        }
    });

    it('keeps every locale key used by the GPUI shell present in all 8 locales', () => {
        const used = new Set<string>();
        for (const file of [
            ...rustFiles('crates/openscrcpy-gpui/src'),
            ...rustFiles('crates/openscrcpy-platform/src'),
        ]) {
            const source = read(file);
            for (const match of source.matchAll(
                /\.(?:tr|t|tf)\(\s*"([A-Za-z0-9_.]+)"/g,
            )) {
                used.add(match[1]);
            }
        }
        // Notification strings live in core and use the same I18n bundles.
        for (const match of read('crates/openscrcpy-core/src/notifications.rs').matchAll(
            /\.(?:t|tf)\(\s*"([A-Za-z0-9_.]+)"/g,
        )) {
            used.add(match[1]);
        }

        expect(used.size).toBeGreaterThan(100);

        const english = flatten(tsLocale('en.ts'));
        for (const key of [...used].sort()) {
            expect(english.has(key), `GPUI uses missing English key ${key}`).toBe(true);
        }

        for (const locale of Object.values(LOCALE_FILES)) {
            const bundle = flatten(tsLocale(`${locale}.ts`));
            for (const key of used) {
                const value = bundle.get(key);
                expect(typeof value, `${locale} is missing GPUI key ${key}`).toBe('string');
                expect(value?.trim().length ?? 0, `${locale} has an empty ${key}`).toBeGreaterThan(0);
                expect(
                    placeholders(value ?? ''),
                    `${locale} changes placeholders in ${key}`,
                ).toEqual(placeholders(english.get(key) ?? ''));
            }
        }
    });

    it('keeps the GPUI updater public key in sync with the Tauri config', () => {
        const updater = read('crates/openscrcpy-platform/src/updater.rs');
        const gpuiKey = updater.match(
            /const APP_UPDATE_PUBKEY_B64: &str = "([^"]+)";/,
        )?.[1];
        const tauriKey = JSON.parse(read('src-tauri/tauri.conf.json'))
            .plugins?.updater?.pubkey;

        expect(gpuiKey).toBeTruthy();
        expect(tauriKey).toBe(gpuiKey);
    });

    it('names every GPUI locale file the same as the TypeScript locales', () => {
        const generated = readdirSync(path.resolve(process.cwd(), 'crates/openscrcpy-core/locales'))
            .filter((file) => file.endsWith('.json'))
            .map((file) => file.replace(/\.json$/, ''))
            .sort();
        expect(generated).toEqual(Object.values(LOCALE_FILES).sort());
    });
});
