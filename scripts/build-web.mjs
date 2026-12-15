#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import postcss from 'postcss';
import parseValue from 'postcss-value-parser';
import * as esbuild from 'esbuild';

const rootDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const srcRenderer = path.join(rootDir, 'src', 'renderer');
const outWeb = path.join(rootDir, 'dist', 'web');

fs.rmSync(outWeb, { recursive: true, force: true });
fs.mkdirSync(outWeb, { recursive: true });

// 1. Bundle renderer entry (with Tauri bridge + app.ts) into dist/web/app.bundle.js
await esbuild.build({
  entryPoints: [path.join(srcRenderer, 'tauriEntry.ts')],
  bundle: true,
  minify: true,
  outfile: path.join(outWeb, 'app.bundle.js'),
  platform: 'browser',
  format: 'iife',
  target: ['chrome110', 'safari16', 'firefox115'],
  logLevel: 'info',
});

// BA Space uses one dark theme. Resolve its scope and color mode at build
// time for desktop WebViews that predate CSS @scope and light-dark().
await esbuild.build({
  entryPoints: [path.join(srcRenderer, 'astryx.css')],
  bundle: true,
  outdir: outWeb,
  assetNames: 'fonts/[name]',
  loader: { '.woff2': 'file' },
  plugins: [{
    name: 'astryx-dark',
    setup(build) {
      build.onLoad({ filter: /(?:astryx|theme)\.css$/ }, ({ path: file }) => {
        const css = postcss.parse(fs.readFileSync(file, 'utf8'), { from: file });
        css.walkAtRules('scope', rule => rule.replaceWith(...rule.nodes));
        css.walkDecls(decl => {
          if (!decl.value.includes('light-dark(')) return;
          const value = parseValue(decl.value);
          value.walk(node => {
            if (node.type !== 'function' || node.value !== 'light-dark') return;
            const comma = node.nodes.findIndex(part => part.type === 'div' && part.value === ',');
            node.type = 'word';
            node.value = parseValue.stringify(node.nodes.slice(comma + 1));
          });
          decl.value = value.toString();
        });
        return { contents: css.toString(), loader: 'css' };
      });
    },
  }],
});

// 2. Copy static renderer assets and the bundled font license
fs.copyFileSync(path.join(srcRenderer, 'styles.css'), path.join(outWeb, 'styles.css'));
fs.copyFileSync(path.join(rootDir, 'node_modules/@astryxdesign/theme-neutral/fonts/figtree.LICENSE.txt'),
  path.join(outWeb, 'fonts/figtree.LICENSE.txt'));
fs.cpSync(path.join(srcRenderer, 'icons'), path.join(outWeb, 'icons'), { recursive: true });

// 3. Copy index.html into dist/web
fs.copyFileSync(path.join(srcRenderer, 'index.html'), path.join(outWeb, 'index.html'));

console.log(`Built Tauri web assets -> ${path.relative(rootDir, outWeb)}`);
