import { registerHooks } from "node:module";

// Supply only the host's print sink. Node evaluates the unmodified TS entry.
registerHooks({
  resolve(specifier, context, next) {
    if (specifier === "@embedts/sdk/system") {
      return { url: "data:text/javascript,export const print = console.log", shortCircuit: true };
    }
    return next(specifier, context);
  },
});
const { main } = await import(process.argv[2] ?? "./semantics.ts");
await main();
