import { lstatSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const compiler = fileURLToPath(new URL('../packages/builder/bin/embedts.mjs', import.meta.url));
const output = 'dist';
const stage = mkdtempSync('.embedts-build-');
const next = join(stage, 'app');
const previous = join(stage, 'previous');

function publish() {
  const existing = lstatSync(output, { throwIfNoEntry: false });
  if (existing) {
    if (!existing.isDirectory()) throw new Error('dist is not an application directory');
    const appId = JSON.parse(readFileSync('launcher.json', 'utf8')).id;
    const files = readdirSync(output).sort();
    if (files.length !== 2 || !files.includes(appId) || !files.includes('build-report.json')) {
      throw new Error('dist does not contain a generated application directory');
    }
    const report = JSON.parse(readFileSync(join(output, 'build-report.json'), 'utf8'));
    if (report.applications?.length !== 1 || report.applications[0].id !== appId) {
      throw new Error('dist belongs to a different application');
    }
    renameSync(output, previous);
  }
  try {
    renameSync(next, output);
  } catch (error) {
    if (lstatSync(previous, { throwIfNoEntry: false })) {
      try {
        renameSync(previous, output);
      } catch (restoreError) {
        throw new Error(`could not publish dist (${error.message}); previous build is at ${previous} (${restoreError.message})`);
      }
    }
    throw error;
  }
  rmSync(previous, { recursive: true, force: true });
}

try {
  const result = spawnSync(process.execPath, [compiler, 'app', '.', '--out', next], {
    stdio: ['inherit', 'pipe', 'inherit'],
  });
  if (result.error) throw result.error;
  if (result.status === 0) {
    publish();
    console.log(`application -> ${output}`);
  } else {
    process.exitCode = result.status ?? 1;
  }
} catch (error) {
  console.error(`embedts example: ${error.message}`);
  process.exitCode = 1;
} finally {
  if (!lstatSync(previous, { throwIfNoEntry: false })) rmSync(stage, { recursive: true, force: true });
}
