// The page's side of the workers: calls as promises.
import type { Failure, Request, Response } from "./protocol";

export class WorkerFailure extends Error {
  constructor(readonly failure: Failure) { super(failure.message); }
}

interface Pending { resolve: (v: unknown) => void; reject: (e: unknown) => void }

export class WorkerClient {
  private worker: Worker;
  private pending = new Map<number, Pending>();
  /** The methods called with `latest` that are running, with the call that waits for its turn. */
  private running = new Map<string, { next?: (newest: boolean) => void }>();
  private last = 0;

  /** `make` starts the worker; `wasm` is the module that all the workers share. */
  constructor(private make: () => Worker, private wasm: Promise<WebAssembly.Module>) {
    this.worker = this.open();
  }

  private open(): Worker {
    const worker = this.make();
    worker.onmessage = (e: MessageEvent<Response>) => {
      const r = e.data;
      const p = this.pending.get(r.id);
      this.pending.delete(r.id);
      if ("failure" in r) p?.reject(new WorkerFailure(r.failure));
      else p?.resolve(r.value);
    };
    // A panic of the WASM is an answer; this is a worker that could not start
    worker.onerror = (e) => this.fail(new Error(e.message || "worker error"));
    this.wasm.then((wasm) => worker.postMessage({ wasm }), (e) => this.fail(e));
    return worker;
  }

  private fail(e: unknown) {
    for (const p of this.pending.values()) p.reject(e);
    this.pending.clear();
  }

  async call<T>(method: string, ...args: unknown[]): Promise<T> {
    const worker = this.worker;
    await this.wasm;
    if (worker !== this.worker) throw new Restarted();
    const request: Request = { id: ++this.last, method, args };
    return new Promise<T>((resolve, reject) => {
      this.pending.set(request.id, { resolve: resolve as (v: unknown) => void, reject });
      worker.postMessage(request);
    });
  }

  /**
   * A call of which only the newest matters: while one with the same `method` is running, the next ones wait and only the
   * last of them is sent. The others give `undefined`, and so does a call that fails.
   */
  async latest<T>(method: string, ...args: unknown[]): Promise<T | undefined> {
    let slot = this.running.get(method);
    if (slot) {
      slot.next?.(false);
      const newest = await new Promise<boolean>((resolve) => { slot!.next = resolve; });
      if (!newest) return undefined;
    } else {
      this.running.set(method, (slot = {}));
    }
    try {
      return await this.call<T>(method, ...args);
    } catch {
      return undefined;
    } finally {
      const next = slot.next;
      slot.next = undefined;
      if (next) next(true);
      else this.running.delete(method);
    }
  }

  /** Waits until all calls are answered, at most `ms`; then stops the worker and starts a new one. `true`: it had to. */
  async settle(ms: number): Promise<boolean> {
    const end = performance.now() + ms;
    while (this.pending.size > 0 && performance.now() < end) await new Promise((r) => setTimeout(r, 5));
    if (this.pending.size === 0) return false;
    this.worker.terminate();
    this.worker = this.open();
    this.fail(new Restarted());
    return true;
  }
}

/** The worker was stopped before it answered. */
export class Restarted extends Error {}

/** Compiles the WASM module, while it is downloaded where the server gives it the right type. */
export async function compileWasm(url: string): Promise<WebAssembly.Module> {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url}: ${response.status}`);
  if (response.headers.get("content-type")?.startsWith("application/wasm")) return WebAssembly.compileStreaming(response);
  return WebAssembly.compile(await response.arrayBuffer());
}
