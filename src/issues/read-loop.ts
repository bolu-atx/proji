// Runs reads one at a time, with one more if something changed meanwhile. A result is dropped when
// a newer request came after it started, or when it is older than the revision on screen. The old
// rows stay on screen until the new ones arrive. A failed read keeps them.

/** What the loop needs. `query` makes the request from the current choices. `accept` shows a result
 * (it may wait, to keep the scroll position). `failed` shows Rust's error. */
export interface ReaderOptions<Q, R> {
  run: (query: Q) => Promise<R>;
  query: () => Q;
  /** Whether a result may be shown: false for an older revision of the same data. */
  fresh: (result: R, query: Q) => boolean;
  accept: (result: R, query: Q, current: () => boolean) => Promise<void>;
  failed: (message: string) => void;
}

/** Makes the loop. `request()` asks for a read. `close()` drops what is running. */
export function createReader<Q, R>(options: ReaderOptions<Q, R>) {
  let running = false;
  let again = false;
  let closed = false;
  let number = 0; // the number of the newest request that started

  async function loop() {
    running = true;
    try {
      while (!closed) {
        again = false;
        const mine = ++number;
        const query = options.query();
        let result: R;
        try {
          result = await options.run(query);
        } catch (error) {
          if (!closed && !again) options.failed(error instanceof Error ? error.message : String(error));
          if (again) continue;
          break;
        }
        if (closed) break;
        if (again) continue; // something changed while it ran: read again, drop this one
        if (options.fresh(result, query)) await options.accept(result, query, () => !closed && mine === number && !again);
        if (!again) break;
      }
    } finally {
      running = false;
    }
  }

  return {
    request() {
      again = true;
      if (!running && !closed) void loop();
    },
    close() {
      closed = true;
      again = false;
      number++;
    },
  };
}
