/**
 * File: notes/useNoteKeys.test.ts
 * Purpose: Protect the note window's keys: Escape is left to an input method during a composition, stops a running timer, else closes; keys that open no panel and the shortcut's `notes-focus` give the editor the keyboard back, while the list key does not, and neither takes it from a list, guide or find bar holding it.
 * Contents: cases for useNoteKeys over a mocked bridge.
 */
import type { EditorView } from "@codemirror/view";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { useNote } from "./useNote";
import { useNoteKeys } from "./useNoteKeys";

afterEach(() => { clearMocks(); document.body.innerHTML = ""; });

/** Adds a focusable element to the page. Input: its tag. Return: the element. */
const place = (tag: "textarea" | "input" | "div") => {
  const el = document.body.appendChild(document.createElement(tag));
  el.tabIndex = 0;
  return el;
};

/** Builds the bindings over a fake note, spies and a real editor element. Inputs: whether a timer runs and what pin returns. Return: the bindings, the spies, the editor and the disposer. */
function setup(running = false, pinned: () => unknown = () => undefined) {
  mockIPC(() => undefined, { shouldMockEvents: true });
  const editor = place("textarea");
  const spy = { close: vi.fn(), pin: vi.fn(pinned), list: vi.fn(), stop: vi.fn(), focus: vi.fn(() => editor.focus()) };
  const note = { close: spy.close, pin: spy.pin, flush: () => Promise.resolve(true), open: () => ({ note: { id: 1, pinned: false } }) } as unknown as ReturnType<typeof useNote>;
  const [keys, dispose] = createRoot((d) => [useNoteKeys(note, spy.list, () => undefined, () => undefined, { running: () => running, stop: spy.stop }, spy.focus), d] as const);
  /** Presses a binding. Input: its key and whether a composition started. Return: whether it was handled. */
  const press = (key: string, compositionStarted = false) => keys.find((b) => b.key === key)!.run!({ compositionStarted } as EditorView);
  return { spy, press, editor, dispose };
}

describe("useNoteKeys Escape", () => {
  it("is left to the input method during a composition and closes the note otherwise", () => {
    const { spy, press, dispose } = setup();
    expect(press("Escape", true)).toBe(false);
    expect(spy.close).not.toHaveBeenCalled();
    expect(press("Escape")).toBe(true);
    expect(spy.close).toHaveBeenCalledOnce();
    dispose();
  });

  it("stops a running timer and keeps the caret in the editor", async () => {
    const { spy, press, dispose } = setup(true);
    press("Escape");
    expect(spy.stop).toHaveBeenCalledOnce();
    expect(spy.close).not.toHaveBeenCalled();
    await vi.waitFor(() => expect(spy.focus).toHaveBeenCalledOnce());
    dispose();
  });
});

describe("useNoteKeys focus", () => {
  it("gives the editor the keyboard back after pin, but not after opening the list", async () => {
    const { spy, press, dispose } = setup();
    press("Mod-Shift-p");
    expect(spy.pin).toHaveBeenCalledWith(1, true);
    await vi.waitFor(() => expect(spy.focus).toHaveBeenCalledOnce());
    press("Mod-p");
    await vi.waitFor(() => expect(spy.list).toHaveBeenCalledOnce());
    expect(spy.focus).toHaveBeenCalledOnce();
    dispose();
  });

  it("focuses the editor when the shortcut brings the window to the front", async () => {
    const { spy, dispose } = setup();
    await vi.waitFor(async () => {
      await emit("notes-focus");
      expect(spy.focus).toHaveBeenCalled();
    });
    dispose();
  });
});

describe("useNoteKeys focus ownership", () => {
  it("leaves the keyboard with a guide or find bar opened while pin was settling", async () => {
    for (const tag of ["div", "input"] as const) {
      let settle = () => undefined as void;
      const { spy, press, editor, dispose } = setup(false, () => new Promise<void>((done) => (settle = done)));
      editor.focus();
      press("Mod-Shift-p");
      const panel = place(tag);
      panel.focus();
      settle();
      await new Promise((done) => setTimeout(done));
      expect(document.activeElement).toBe(panel);
      expect(spy.focus).not.toHaveBeenCalled();
      dispose();
      document.body.innerHTML = "";
    }
  });

  it("gives the editor the keyboard after pin only when nothing holds it", async () => {
    const { press, editor, dispose } = setup();
    press("Mod-Shift-p");
    await vi.waitFor(() => expect(document.activeElement).toBe(editor));
    dispose();
  });

  it("focuses the editor on notes-focus with nothing focused, but keeps an open list's field", async () => {
    const { editor, dispose } = setup();
    await vi.waitFor(async () => {
      await emit("notes-focus");
      expect(document.activeElement).toBe(editor);
    });
    const list = place("input");
    list.focus();
    await emit("notes-focus");
    expect(document.activeElement).toBe(list);
    dispose();
  });

  it("takes the keyboard back from a focused timer strip on notes-focus", async () => {
    const { editor, dispose } = setup();
    const strip = place("div");
    strip.tabIndex = 0;
    strip.setAttribute("data-yields-focus", "");
    strip.focus();
    await vi.waitFor(async () => {
      await emit("notes-focus");
      expect(document.activeElement).toBe(editor);
    });
    dispose();
  });
});
