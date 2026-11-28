/**
 * File: useNoteKeys.ts
 * Purpose: The note window's keys and its listeners: moving between notes, trash, pin, list, Escape (stops a timer, else closes); closing from the shortcut and the caret back in the editor when the shortcut brings the window to the front; AutoPaste on and off, saving when the window loses the keyboard. Keys that open no panel of their own leave the caret in the editor.
 * Contents: useNoteKeys — the bindings the editor takes (the list keys are in `editor/lists.ts`), with the listeners set up for the window's life.
 */
import type { KeyBinding } from "@codemirror/view";
import { listen } from "@tauri-apps/api/event";
import { onCleanup, onMount } from "solid-js";
import type { useNote } from "./useNote";

/** Wraps a key action so the editor counts the key as handled. Input: the action. Return: the key handler. */
const run = (work: () => unknown) => () => { void work(); return true; };

/** Wraps a key action like `run`, then gives the editor the keyboard back, failed or not. Inputs: the action and the editor's focus. Return: the key handler. */
const stay = (work: () => unknown, focus: () => void) => run(() => Promise.resolve(work()).finally(focus));

/** The window's key bindings and listeners; the shortcut pressed again or the window losing the keyboard saves what is typed first; `notes-focus` (the shortcut bringing the window to the front) calls `focus`. Esc stops a running timer first (the note is already saved); with none, it closes the note; during an input method's composition it is the input method's (CodeMirror skips keys only once the composition has text). */
export function useNoteKeys(note: ReturnType<typeof useNote>, showList: () => void, onHelp: () => void, onCollect: () => void, timer: { running: () => boolean; stop: () => void }, focus: () => void): KeyBinding[] {
  onMount(() => {
    const off = listen("notes-close", () => void note.close());
    const offFocus = listen("notes-focus", focus);
    /** Saves what is typed when the window loses the keyboard. */
    const save = () => void note.flush();
    window.addEventListener("blur", save);
    onCleanup(() => {
      window.removeEventListener("blur", save);
      void off.then((unlisten) => unlisten());
      void offFocus.then((unlisten) => unlisten());
    });
  });
  return [
    { key: "Mod-[", run: stay(() => note.go("older"), focus) },
    { key: "Mod-]", run: stay(() => note.go("newer"), focus) },
    { key: "Mod-1", run: stay(() => note.go("newest"), focus) },
    { key: "Mod-Shift-1", run: stay(note.promote, focus) },
    { key: "Mod-n", run: stay(() => note.go("new"), focus) },
    { key: "Mod-d", run: stay(() => note.trash(), focus) },
    { key: "Mod-Shift-p", run: stay(() => note.pin(note.open().note.id, !note.open().note.pinned), focus) },
    { key: "Mod-p", run: run(() => note.flush().then((saved) => saved && showList())) },
    { key: "Mod-/", run: run(onHelp) },
    { key: "Mod-Shift-v", run: stay(onCollect, focus) },
    { key: "Escape", run: (view) => !view.compositionStarted && (timer.running() ? stay(timer.stop, focus) : run(note.close))() },
  ];
}
