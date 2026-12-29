interface WasmModule {
  readonly default: () => Promise<unknown>;
  readonly run: (source: string, seed: number) => string;
}

interface RunRequest {
  readonly source: string;
  readonly seed: number;
}

let modulePromise: Promise<WasmModule> | undefined;

function loadWasm(): Promise<WasmModule> {
  modulePromise ??= (async () => {
    const moduleUrl = new URL(
      "/Kakoi/assets/wasm/kakoi_playground.js",
      self.location.origin,
    ).href;
    const module = await import(/* @vite-ignore */ moduleUrl) as WasmModule;
    await module.default();
    return module;
  })();
  return modulePromise;
}

self.addEventListener("message", async (event: MessageEvent<RunRequest>) => {
  try {
    const wasm = await loadWasm();
    const result = JSON.parse(wasm.run(event.data.source, event.data.seed)) as unknown;
    self.postMessage({ result });
  } catch (error) {
    self.postMessage({
      error: error instanceof Error ? error.message : "WebAssembly initialization failed",
    });
  }
});
