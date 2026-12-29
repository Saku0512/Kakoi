export {};

interface SourceSpan {
  readonly start: number;
  readonly end: number;
}

interface RelatedDiagnostic {
  readonly message: string;
  readonly span: SourceSpan;
  readonly line: number;
  readonly column: number;
}

interface PlaygroundDiagnostic {
  readonly code: string;
  readonly message: string;
  readonly span: SourceSpan;
  readonly line: number;
  readonly column: number;
  readonly related: readonly RelatedDiagnostic[];
}

interface PlaygroundResult {
  readonly ok: boolean;
  readonly status: number;
  readonly stdout: string;
  readonly diagnostics: readonly PlaygroundDiagnostic[];
  readonly runtimeError: string | null;
}

interface PlaygroundLabels {
  readonly ready: string;
  readonly running: string;
  readonly success: string;
  readonly failed: string;
  readonly noOutput: string;
  readonly timedOut: string;
  readonly loadFailed: string;
}

interface WorkerResponse {
  readonly result?: PlaygroundResult;
  readonly error?: string;
}

// Compiler spans count UTF-8 bytes; textarea selections count UTF-16 code units.
export function selectionForByteSpan(source: string, span: SourceSpan): SourceSpan {
  const bytes = new TextEncoder().encode(source);
  const decoder = new TextDecoder();
  return {
    start: decoder.decode(bytes.subarray(0, span.start)).length,
    end: decoder.decode(bytes.subarray(0, span.end)).length,
  };
}

function executeInWorker(
  workerUrl: string,
  source: string,
  seed: number,
  timeoutMessage: string,
): Promise<PlaygroundResult> {
  return new Promise((resolve, reject) => {
    const worker = new Worker(workerUrl, { type: "module", name: "kakoi-playground" });
    const timer = window.setTimeout(() => {
      worker.terminate();
      reject(new Error(timeoutMessage));
    }, 4_000);
    const finish = () => {
      window.clearTimeout(timer);
      worker.terminate();
    };
    worker.addEventListener("message", (event: MessageEvent<WorkerResponse>) => {
      finish();
      if (event.data.result) {
        resolve(event.data.result);
      } else {
        reject(new Error(event.data.error ?? "WebAssembly worker failed"));
      }
    }, { once: true });
    worker.addEventListener("error", () => {
      finish();
      reject(new Error("WebAssembly worker failed"));
    }, { once: true });
    worker.postMessage({ source, seed });
  });
}

function resultText(result: PlaygroundResult, labels: PlaygroundLabels): string {
  const parts: string[] = [];
  if (result.stdout) parts.push(result.stdout.trimEnd());
  for (const diagnostic of result.diagnostics) {
    parts.push(`${diagnostic.line}:${diagnostic.column}: ${diagnostic.code}: ${diagnostic.message}`);
    for (const related of diagnostic.related) {
      parts.push(`  = ${related.line}:${related.column}: ${related.message}`);
    }
  }
  if (result.runtimeError) parts.push(result.runtimeError);
  return parts.join("\n") || labels.noOutput;
}

const form = document.querySelector<HTMLFormElement>("#playground-form");
const sourceInput = document.querySelector<HTMLTextAreaElement>("#playground-source");
const seedInput = document.querySelector<HTMLInputElement>("#playground-seed");
const runButton = document.querySelector<HTMLButtonElement>("#playground-run");
const output = document.querySelector<HTMLElement>("#playground-output");
const status = document.querySelector<HTMLElement>("#playground-status");
const labelData = document.querySelector<HTMLScriptElement>("#playground-labels");
const workerUrl = document.body.dataset.playgroundWorker;

if (form && sourceInput && seedInput && runButton && output && status &&
    labelData?.textContent && workerUrl) {
  const labels = JSON.parse(labelData.textContent) as PlaygroundLabels;
  const initialOutput = output.textContent ?? "";

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    seedInput.setCustomValidity("");
    const seed = Number(seedInput.value);
    if (!/^\d+$/.test(seedInput.value) || !Number.isSafeInteger(seed) || seed > 0xffff_ffff) {
      seedInput.setCustomValidity(seedInput.dataset.invalid ?? "Invalid seed");
      seedInput.reportValidity();
      return;
    }
    if (typeof WebAssembly === "undefined") {
      status.textContent = labels.failed;
      output.textContent = labels.loadFailed;
      return;
    }

    runButton.disabled = true;
    form.toggleAttribute("data-running", true);
    sourceInput.setAttribute("aria-invalid", "false");
    status.textContent = labels.running;
    try {
      const result = await executeInWorker(workerUrl, sourceInput.value, seed, labels.timedOut);
      output.textContent = resultText(result, labels);
      status.textContent = result.ok ? labels.success : labels.failed;
      const primary = result.diagnostics[0];
      if (primary) {
        sourceInput.setAttribute("aria-invalid", "true");
        sourceInput.focus();
        const selection = selectionForByteSpan(sourceInput.value, primary.span);
        sourceInput.setSelectionRange(selection.start, selection.end);
      }
    } catch (error) {
      status.textContent = labels.failed;
      output.textContent = error instanceof Error ? error.message : labels.loadFailed;
    } finally {
      runButton.disabled = false;
      form.removeAttribute("data-running");
    }
  });

  form.addEventListener("reset", () => {
    queueMicrotask(() => {
      sourceInput.setAttribute("aria-invalid", "false");
      status.textContent = labels.ready;
      output.textContent = initialOutput;
      sourceInput.focus();
    });
  });

  sourceInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey) && !event.isComposing &&
        !runButton.disabled) {
      event.preventDefault();
      form.requestSubmit(runButton);
    }
  });
}
