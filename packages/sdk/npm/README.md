# @embed-typescript/sdk

TypeScript declarations, TSX widgets and Canvas helpers for [EmbedTS](https://github.com/umbrella22/EmbedTypescript).
EmbedTS compiles your application to native code. The host provides the runtime services;
this package is **not** a Node.js runtime, compiler or simulator.

## Start a project without a checkout

With Rust 1.100+ and a host linker, run in an empty directory:

```sh
cargo install embedts-builder --version '=VERSION' --locked
npm install --save-exact --ignore-scripts @embed-typescript/sdk@VERSION
embedts init counter --sdk node_modules/@embed-typescript/sdk/abi4
embedts check counter/scripts/main.tsx
embedts dev counter/scripts/main.tsx --input counter/.embedts-src/input.json --steps 24 --out replay
```

Open `replay/index.html` and step through Add, Add, Reset. To use the live simulator,
install the CLI with `--features scope` (requires libclang and a C toolchain).

## Which SDK path?

- **CLI templates and dangoOS factory apps** import `@embedts/sdk/view`, etc.
  Point `--sdk` at the **abi4** subdirectory. It contains the original package manifest,
  license and source. `init` copies them into your project; no npm install is needed to
  build that project again.
- **New apps importing `@embed-typescript/sdk/view`**, etc. can instead set
  `{"sdk":"node_modules/@embed-typescript/sdk"}` in `embedts.workspace.json` next to
  `node_modules`. Do not mix import scopes. Both manifests reference the same sources.

[SDK reference](https://github.com/umbrella22/EmbedTypescript/tree/sdk-vVERSION/packages/sdk) ·
[Getting started](https://github.com/umbrella22/EmbedTypescript/blob/sdk-vVERSION/docs/guides/first-app.md)
