import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";

const root = import.meta.dirname;
const require = createRequire(import.meta.url);
const ts = require(process.argv[2] ? resolve(process.argv[2]) : "typescript");
const config = ts.getParsedCommandLineOfConfigFile(join(root, "tsconfig.json"), {}, {
  ...ts.sys,
  onUnRecoverableConfigFileDiagnostic: d => assert.fail(d.messageText),
});
assert.deepEqual(config.errors, []);

const page = join(root, "pages/Dashboard.tsx");
const tag = join(root, "components/Heading.tsx");
const props = join(root, "components/types.ts");
const contracts = join(root, "contracts.tsx");
const probe = join(root, "complete.tsx");
const auto = join(root, "auto.tsx");

// Model partially typed buffers in memory. The fixture, SDK and standard
// libraries are loaded through the editor's own TypeScript installation.
const overlays = new Map([
  [probe, `
    import { Heading } from "./components/Heading";
    import { open } from "@embedts/sdk/display";
    function preview() {
      <Head />;
      <Heading  />;
      <Heading heading={22} mode="" />;
      <rect  />;
      open().frame("#000", ctx => { ctx. });
    }
  `],
  [auto, "export function preview() { <Head />; }"],
  [contracts, ts.sys.readFile(contracts).replaceAll("@ts-expect-error", "expect error")],
]);
const read = file => overlays.get(file) ?? ts.sys.readFile(file);
const ls = ts.createLanguageService({
  ...ts.sys,
  useCaseSensitiveFileNames: () => ts.sys.useCaseSensitiveFileNames,
  getCompilationSettings: () => config.options,
  getScriptFileNames: () => [...new Set([...config.fileNames, ...overlays.keys()])],
  getScriptVersion: () => "0",
  getScriptSnapshot(file) {
    const text = read(file);
    if (text !== undefined) return ts.ScriptSnapshot.fromString(text);
  },
  getDefaultLibFileName: options => ts.getDefaultLibFilePath(options),
});

function position(file, before) {
  const offset = read(file).indexOf(before);
  assert.notEqual(offset, -1, before);
  return offset + before.length;
}

function completions(before) {
  return ls.getCompletionsAtPosition(probe, position(probe, before), {}).entries.map(e => e.name);
}

function symbol(before, name, definition, hover) {
  const at = position(page, before);
  const defs = ls.getDefinitionAtPosition(page, at);
  assert(defs.some(d => d.fileName === definition && d.name === name), name);
  const info = ls.getQuickInfoAtPosition(page, at);
  assert(ts.displayPartsToString(info.displayParts).includes(hover), hover);
  assert(ts.displayPartsToString(info.documentation).length > 0, name);
  for (const locations of [
    ls.getReferencesAtPosition(page, at),
    ls.findRenameLocations(page, at, false, false),
  ]) {
    for (const file of [definition, page, contracts]) {
      assert(locations.some(loc => loc.fileName === file), `${name} in ${file}`);
    }
  }
}

for (const file of config.fileNames) {
  assert.deepEqual(ls.getSyntacticDiagnostics(file).map(d => d.code), [], file);
  const errors = ls.getSemanticDiagnostics(file).map(d => d.code);
  if (file === contracts) {
    assert.deepEqual(errors, [2345, 2786, 2322, 2741, 2322, 2339, 2339, 2339, 2339, 2345]);
  } else {
    assert.deepEqual(errors, [], file);
  }
}
symbol("<He", "Heading", tag, "Heading(");
symbol("<Heading he", "heading", props, "heading: number");
assert(completions("<Head").includes("Heading"));
assert.deepEqual(completions("<Heading ").sort(), ["heading", "mode"]);
assert.deepEqual(completions('mode="').sort(), ["live", "replay"]);
const rect = completions("<rect ");
for (const field of ["fill", "height", "width"]) assert(rect.includes(field));
const frame = completions("ctx.");
assert(frame.includes("fillRect"));
for (const field of ["frame", "begin", "present", "close"]) assert(!frame.includes(field));

const prefs = { includeCompletionsForModuleExports: true, includeCompletionsWithInsertText: true };
const at = position(auto, "<Head");
const suggestion = ls.getCompletionsAtPosition(auto, at, prefs).entries.find(e => e.name === "Heading");
assert(suggestion);
const details = ls.getCompletionEntryDetails(auto, at, suggestion.name, {}, suggestion.source, prefs, suggestion.data);
const edit = details.codeActions[0].changes[0].textChanges[0].newText;
assert.match(edit, /import \{ Heading \} from ["']\.\/components\/Heading["']/);
ls.dispose();
console.log(`TypeScript ${ts.version}: navigation, hover, references, rename, completions, auto-import and diagnostics passed`);
