import { spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import { createInterface } from "node:readline";

export type View = "chart" | "rows" | "table" | "text" | "ring" | "gauge" | "bar";
export interface Options {
  unit?: string;
  max?: number;
  samples?: number;
  choices?: string[];
}
export interface State {
  status: string;
  choice: number | null;
  pinned: boolean;
  readings: number;
}

/** A private child session by default. Close with shutdown() in a finally block. */
export class Session {
  private child: ChildProcessWithoutNullStreams;
  private lines: AsyncIterator<string>;
  private queue: Promise<void> = Promise.resolve();
  private stopped = false;
  private failure?: Error;
  private exited: Promise<void>;

  constructor(binary = "telltale", shared = false) {
    this.child = spawn(binary, shared ? ["publish"] : ["serve", "--stdio"]);
    this.lines = createInterface({ input: this.child.stdout })[Symbol.asyncIterator]();
    this.child.stderr.pipe(process.stderr, { end: false });
    this.child.once("error", error => { this.failure = error; });
    this.child.stdin.on("error", error => { this.failure = error; });
    this.exited = new Promise(resolve => this.child.once("close", () => resolve()));
  }

  private request<T = void>(id: string, op: string, data: object = {}): Promise<T> {
    if (this.stopped) return Promise.reject(new Error("Session closed"));
    const line = JSON.stringify({ ...data, v: 1, id, op });
    if (Buffer.byteLength(line) > 65536) return Promise.reject(new Error("Request exceeds 64 KiB"));
    const response = this.queue.then(async () => {
      if (this.failure) throw this.failure;
      this.child.stdin.write(line + "\n");
      const next = await this.lines.next();
      if (next.done) throw this.failure ?? new Error("Viewer disconnected");
      const reply = JSON.parse(next.value);
      if (!reply.ok) throw new Error(reply.error);
      return (op === "inspect" ? reply : undefined) as T;
    });
    this.queue = response.then(() => {}, () => {});
    return response;
  }

  create(id: string, view: View, title: string, options: Options = {}) {
    return this.request(id, "create", { ...options, view, title });
  }
  append(id: string, value: string | number) { return this.request(id, "append", { value }); }
  update(id: string, value: string | number) { return this.request(id, "update", { value }); }
  inspect(id: string) { return this.request<State>(id, "inspect"); }
  close(id: string) { return this.request(id, "close"); }

  async shutdown() {
    this.stopped = true;
    await this.queue;
    this.child.stdin.end();
    const timeout = setTimeout(() => this.child.kill("SIGKILL"), 3000);
    try { await this.exited; } finally { clearTimeout(timeout); }
  }
}
