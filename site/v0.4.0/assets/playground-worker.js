"use strict";
let modulePromise;
function loadWasm() {
    modulePromise ??= (async () => {
        const moduleUrl = new URL("/Kakoi/v0.4.0/assets/wasm/kakoi_playground.js", self.location.origin).href;
        const module = await import(moduleUrl);
        await module.default();
        return module;
    })();
    return modulePromise;
}
self.addEventListener("message", async (event) => {
    try {
        const wasm = await loadWasm();
        const result = JSON.parse(wasm.run(event.data.source, event.data.seed));
        self.postMessage({ result });
    }
    catch (error) {
        self.postMessage({
            error: error instanceof Error ? error.message : "WebAssembly initialization failed",
        });
    }
});
