import { build } from 'esbuild';
import { resolve } from 'node:path';
import fs from 'node:fs';
const packages = ['bpmn-moddle', 'moddle', 'moddle-xml', 'min-dash', 'saxen'];
const licenses = packages.map(name => `${name}\n${fs.readFileSync(resolve(import.meta.dirname, '../node_modules', name, 'LICENSE'), 'utf8')}`).join('\n\n');
await build({
  entryPoints: [resolve(import.meta.dirname, 'bpmn-auto-layout-entry.mjs')],
  outfile: resolve(import.meta.dirname, '../../software-schematic-cli/assets/bpmn-auto-layout.cjs'),
  banner: { js: `/* bpmn-auto-layout 2.0.0-alpha.2 — MIT; bpmn.io contributors.\nBundled dependencies:\n${licenses}\n*/` },
  bundle: true,
  platform: 'node',
  format: 'cjs',
  target: 'node22.12',
  minify: true,
  legalComments: 'inline',
});
