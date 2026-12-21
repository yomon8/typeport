// Include the notices for the selected Cargo build in the embedded UI.
import { execFileSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { writeFileSync, readdirSync, readFileSync } from 'node:fs';

const mock = process.argv[2] === 'mock';
const target = mock
  ? execFileSync('rustc', ['--print', 'host-tuple'], { encoding: 'utf8' }).trim()
  : process.argv[2];
const features = mock ? ['--features', 'mock'] : ['--no-default-features'];
const { packages } = JSON.parse(execFileSync('cargo', [
  'metadata', '--offline', '--locked', '--format-version', '1',
  '--filter-platform', target, ...features,
], { maxBuffer: 16 << 20 }));
// Metadata also lists development dependencies. Only ship notices for crates
// selected by this build, including its build-time dependencies.
const selected = new Set(execFileSync('cargo', [
  'tree', '--offline', '--locked', '--target', target, ...features,
  '--edges', 'normal,build', '--prefix', 'none', '--format', '{p}',
], { encoding: 'utf8' }).split(/\r?\n/));
const notices = new Map();
for (const pkg of packages.filter(p => p.source)) {
  if (!selected.has(pkg.name + ' v' + pkg.version)) continue;
  const dir = dirname(pkg.manifest_path);
  const files = readdirSync(dir).filter(f => /^(license|notice)/i.test(f));
  let texts = files.map(f => readFileSync(join(dir, f), 'utf8').trim());
  if (['include_dir', 'include_dir_macros'].includes(pkg.name)) {
    texts = [readFileSync('LICENSE', 'utf8').replace(/^Copyright.*$/m, 'Copyright Michael Bryan')];
  }
  if (!texts.length) throw new Error('Missing license for ' + pkg.name);
  for (const text of texts) {
    if (!notices.has(text)) notices.set(text, []);
    notices.get(text).push(pkg.name + ' ' + pkg.version);
  }
}
let output = readFileSync('web/public/licenses.txt', 'utf8');
for (const [text, crates] of notices) {
  output += '\n' + crates.join(', ') + '\n\n' + text + '\n';
}
writeFileSync('web/dist/licenses.txt', output);
