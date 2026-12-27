// How the Crafting page talks to the Rust side (spec 0005, "Contracts"), or
// to a mock when the page runs in a plain browser.

/** An Item to show, as the Rust side sends it. */
export interface ItemPayload {
  itemText: string;
  showChances: boolean;
  wide: boolean;
}

export interface Api {
  /** The last payload, for a page that loaded after its event. */
  initial(): Promise<ItemPayload | null>;
  onItem(handler: (payload: ItemPayload) => void): void;
  /** The height the content needs, in CSS pixels, so the window fits it. */
  reportSize(height: number): void;
  /** Stores the narrow / wide choice and resizes the window. */
  setWide(wide: boolean): void;
  /** The header was pressed: the Rust side moves the window with the cursor. */
  drag(): void;
  /** A text or number field was clicked: the window needs the keyboard. */
  focus(): void;
  /** `Esc` in a field: the keyboard goes back to the game, the window stays. */
  releaseFocus(): void;
  close(): void;
  /** A line for the app's log file. */
  log(message: string): void;
}

interface Tauri {
  core: { invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> };
  event: { listen<T>(event: string, handler: (e: { payload: T }) => void): Promise<unknown> };
}

export const tauri = (window as unknown as { __TAURI__?: Tauri }).__TAURI__;

export function tauriApi(t: Tauri): Api {
  const quiet = (p: Promise<unknown>) => void p.catch(() => {});
  return {
    initial: () => t.core.invoke("get_crafting"),
    onItem: (handler) => quiet(t.event.listen<ItemPayload>("crafting://item", (e) => handler(e.payload))),
    reportSize: (height) => quiet(t.core.invoke("report_crafting_size", { height })),
    setWide: (wide) => quiet(t.core.invoke("set_crafting_wide", { wide })),
    drag: () => quiet(t.core.invoke("drag_crafting")),
    focus: () => quiet(t.core.invoke("focus_crafting")),
    releaseFocus: () => quiet(t.core.invoke("release_crafting_focus")),
    close: () => quiet(t.core.invoke("close_crafting")),
    log: (message) => quiet(t.core.invoke("log_message", { message })),
  };
}
