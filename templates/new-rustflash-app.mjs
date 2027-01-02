import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, '..');
const templateDir = path.join(repoRoot, 'templates', 'rustflash-app');
const appName = process.argv[2];
const destinationArg = process.argv[3];

if (!appName) {
  console.error('Usage: node tools/new-rustflash-app.mjs <AppName> [destination]');
  process.exit(1);
}
if (!/^[A-Za-z_][A-Za-z0-9_-]*$/.test(appName)) {
  console.error('AppName must start with a letter or underscore and contain only letters, digits, underscore, or hyphen.');
  process.exit(1);
}
if (!fs.existsSync(templateDir)) {
  console.error(`Template not found: ${templateDir}`);
  process.exit(1);
}

const crateName = appName.replaceAll('-', '_');
const destination = path.resolve(destinationArg || appName);
if (fs.existsSync(destination)) {
  console.error(`Destination already exists: ${destination}`);
  process.exit(1);
}

const relative = (from, to) => path.relative(from, to).replaceAll('\\', '/') || '.';
const replacements = [
  ['__APP_NAME__', appName],
  ['__CRATE_NAME__', crateName],
  ['__RUSTFLASH_FLEX_PATH__', relative(destination, path.join(repoRoot, 'crates', 'flex'))],
  ['__RUSTFLASH_ROOT__', relative(destination, repoRoot)],
];
const render = (text) => replacements.reduce(
  (result, [token, value]) => result.split(token).join(value),
  text,
);
const textFiles = (directory) => fs.readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
  const file = path.join(directory, entry.name);
  return entry.isDirectory() ? textFiles(file) : [file];
});

try {
  fs.mkdirSync(path.dirname(destination), { recursive: true });
  fs.cpSync(templateDir, destination, { recursive: true });
  for (const file of textFiles(destination)) {
    fs.writeFileSync(file, render(fs.readFileSync(file, 'utf8')));
  }
  const index = path.join(destination, 'index.html');
  if (fs.existsSync(index)) {
    fs.renameSync(index, path.join(destination, `${appName}.html`));
  }
  console.log(`Created RustFlash app: ${appName}`);
  console.log(`Location: ${destination}`);
  console.log('Next: cargo build --release && node build-wasm.mjs');
} catch (error) {
  fs.rmSync(destination, { recursive: true, force: true });
  console.error(error);
  process.exit(1);
}
