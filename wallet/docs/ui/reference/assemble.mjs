#!/usr/bin/env node
/**
 * Builds a working project from the documents: the source files printed in portal-ui-standard.md,
 * the extension parts of this folder and the sample pages.
 *
 *   node wallet/docs/ui/reference/assemble.mjs <empty folder outside the repository>
 *
 * The standard stays the only source of its own files. If its text no longer fits, this program
 * stops instead of guessing.
 */
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '../../../..');
const fail = (text) => {
  console.error(text);
  process.exit(1);
};

const target = process.argv[2] ? resolve(process.argv[2]) : fail('Name an empty folder outside the repository.');
if (!relative(repo, target).startsWith('..')) fail('The folder lies inside the repository. Choose one outside.');
if (existsSync(target) && readdirSync(target).length) fail(`${target} is not empty.`);

const write = (name, text) => {
  const file = join(target, name);
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, text);
};
const once = (text, old, now, what) => {
  if (text.split(old).length !== 2) fail(`The standard has changed: ${what} was not found exactly once.`);
  return text.replace(old, () => now);
};

/* 1. The files of the standard, from its appendices. */
const standard = readFileSync(join(here, '../portal-ui-standard.md'), 'utf8');
const files = [...standard.matchAll(/^## Appendix ([A-I]) · `([^`]+)`.*?^```\w+\n(.*?)^```$/gms)];
if (files.length !== 9) fail(`The standard has ${files.length} appendix files instead of 9.`);
for (const [, , name, text] of files) {
  let out = text;
  /* 2. The one addition to a file of the standard (portal-ui-extensions.md §3.2). */
  if (name === 'src/ui/kit.tsx') {
    out = once(out, '  testId,\n  compact,\n}: {\n  label?: string;\n  value: T | null;', '  testId,\n  compact,\n  ariaLabel,\n}: {\n  label?: string;\n  ariaLabel?: string;\n  value: T | null;', 'the head of Select');
    out = once(out, "<BSelect.Trigger className={cx(compact ? 'h-8 min-w-0 pl-3'", "<BSelect.Trigger aria-label={ariaLabel} className={cx(compact ? 'h-8 min-w-0 pl-3'", 'the button of Select');
  }
  write(name, out);
}

/* 3. The extension parts, the sample pages and the checks. */
cpSync(join(here, 'src'), join(target, 'src'), { recursive: true });
cpSync(join(here, 'checks'), join(target, 'checks'), { recursive: true });

/* 4. The project around them. Versions as used when the sample was checked. */
write('package.json', `${JSON.stringify({
  name: 'portal-reference',
  private: true,
  type: 'module',
  version: '0.0.0',
  scripts: {
    dev: 'vite',
    check: 'tsc -p .',
    build: 'vite build && node inline.mjs',
    strict: 'STRICT=1 vite build',
  },
  dependencies: {
    '@base-ui/react': '1.10.0',
    '@fontsource/ibm-plex-mono': '5.3.2',
    '@fontsource/ibm-plex-sans': '5.3.1',
    '@tanstack/react-query': '5.108.9',
    'framer-motion': '15.0.3',
    'lucide-react': '1.94.0',
    react: '19.3.1',
    'react-dom': '19.3.1',
    'react-router': '7.18.8',
    zustand: '5.1.1',
  },
  devDependencies: {
    '@tailwindcss/vite': '4.3.5',
    '@types/node': '22.20.8',
    '@types/react': '19.3.4',
    '@types/react-dom': '19.3.0',
    '@vitejs/plugin-react': '6.3.1',
    'axe-core': '4.14.1',
    tailwindcss: '4.3.5',
    typescript: '7.1.2',
    vite: '8.4.4',
  },
}, null, 2)}\n`);

write('tsconfig.json', `${JSON.stringify({
  compilerOptions: { target: 'ES2022', module: 'ESNext', moduleResolution: 'Bundler', lib: ['ES2023', 'DOM', 'DOM.Iterable'], jsx: 'react-jsx', strict: true, noEmit: true, skipLibCheck: true, types: ['node'], noUncheckedSideEffectImports: false },
  include: ['src'],
}, null, 2)}\n`);

write('vite.config.ts', `import { defineConfig } from 'vite';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';

/** STRICT=1 builds the way a portal is delivered: every script, style and font is a file of its own origin. */
const strict = process.env.STRICT === '1';
export default defineConfig({
  plugins: [react(), tailwindcss()],
  build: { outDir: strict ? 'dist-strict' : 'dist', assetsInlineLimit: strict ? 0 : 1e8, cssCodeSplit: false, modulePreload: false, reportCompressedSize: false },
});
`);

write('index.html', `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Portal reference</title>
<meta name="viewport" content="width=device-width, initial-scale=1">
</head>
<body><div id="root"></div><script type="module" src="/src/demo/main.tsx"></script></body>
</html>
`);

write('inline.mjs', `/** Puts the built page into one file, dist/reference.html, that opens without a server. */
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
const asset = (end) => readFileSync('dist/assets/' + readdirSync('dist/assets').find((f) => f.endsWith(end)), 'utf8');
const css = asset('.css').replace(/,\\s*url\\((["']?)data:font\\/woff;base64,[^)]*\\)\\s*format\\((["']?)woff\\2\\)/g, '');
const html = readFileSync('dist/index.html', 'utf8')
  .replace(/<script type="module"[^>]*><\\/script>/, '')
  .replace(/<link rel="stylesheet"[^>]*>/, '')
  .replace('</head>', () => '<style>' + css.replaceAll('</style', '<\\\\/style') + '</style></head>')
  .replace('</body>', () => '<script type="module">' + asset('.js').replaceAll('</script', '<\\\\/script') + '</script></body>');
writeFileSync('dist/reference.html', html);
console.log('dist/reference.html', Math.round(html.length / 1024), 'KB');
`);

console.log(`Written to ${target}. Next: npm install, npm run check, npm run build.`);
