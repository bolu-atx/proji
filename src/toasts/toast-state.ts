// The window's toasts (story 8.11): one short message per action, in one stack for every view. It replaces the old notice
// row, which only some views had and which a filtered view made easy to miss. NSH's `ToastManager` keeps the toasts and their
// timers; this file only asks it to advance while a toast is on screen, and keeps what it returns in a signal to draw.
import { cleanup, signal } from "nsh";
import { ToastManager, type ToastEntry } from "nsh/base";

/** How long a message stays when nothing is wrong. */
export const TOAST_MS = 4000;
/** The exit fade, as in docs/design.md (menus and dialogs fade for up to 150 ms). */
const EXIT_MS = 150;
/** How often the manager advances while it holds toasts. */
const TICK_MS = 100;
/** How many toasts show at once: older ones go. */
const VISIBLE = 3;

/** One message. */
export interface ToastItem {
  /** What the action was about, such as `APP-12 → In Progress`, or `null`. */
  title: string | null;
  /** The sentence (Rust's words). */
  text: string;
  /** It stays until the person dismisses it: something went wrong, or the result is not known. */
  sticky: boolean;
}

/** How a message is shown. */
export interface ToastOptions {
  title?: string | null;
  sticky?: boolean;
}

/** One toast as the stack draws it. */
export interface ShownToast extends ToastItem {
  id: string;
  status: ToastEntry["status"];
}

/** Makes the toasts. Call it in a component: its timer ends with it. */
export function createToasts() {
  const manager = new ToastManager({ exitDuration: EXIT_MS });
  const shown = signal<ShownToast[]>([]);
  let expanded = false;
  let timer: ReturnType<typeof setInterval> | undefined;
  let next = 0;
  let disposed = false;

  function publish() {
    shown.set(manager.visible(VISIBLE).map((entry) => ({ ...(entry.value as ToastItem), id: entry.id, status: entry.status })));
  }

  function tick() {
    if (disposed) return;
    if (manager.advance(expanded).changed) publish();
    if (manager.isEmpty()) {
      clearInterval(timer);
      timer = undefined;
    }
  }

  function show(text: string, options: ToastOptions = {}) {
    if (disposed) return;
    const sticky = options.sticky ?? false;
    const item: ToastItem = { title: options.title ?? null, text, sticky };
    manager.push(`toast-${++next}`, item, { timeout: sticky ? null : TOAST_MS });
    publish();
    timer ??= setInterval(tick, TICK_MS);
  }

  function dismiss(id: string) {
    if (disposed) return;
    if (manager.dismiss(id)) publish();
    timer ??= setInterval(tick, TICK_MS);
  }

  cleanup(() => {
    disposed = true;
    clearInterval(timer);
    manager.dispose();
  });

  return {
    /** The toasts to draw, oldest first. */
    shown: shown as () => ShownToast[],
    show,
    dismiss,
    /** The pointer is on the stack: timers stand still. */
    setExpanded(value: boolean) {
      expanded = value;
    },
  };
}

export type Toasts = ReturnType<typeof createToasts>;
