/**
 * File: strip/useMorph.test.ts
 * Purpose: Protect how the Transform Text page treats Rust's answer to a placement (`strip_place`, through Tauri's own `mockIPC`): a malformed answer closes the strip with a sentence the user sees, and a refusal closes it without one.
 * Contents: place — mount the hook, measure one card and return what `strip_close` was sent; cases.
 */
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Open } from "./payload";
import { useMorph } from "./useMorph";

const OPEN: Open = { session: 7, text: "a", rows: [], chips: [], theme: {} };

/** Mounts the morph against a backend whose `strip_place` answers with `answer`, measures one 40 x 20 card and waits for the close. Input: what `strip_place` does. Return: the arguments `strip_close` got. */
async function place(answer: () => unknown) {
  globalThis.ResizeObserver = class {
    observe() {}
    disconnect() {}
    unobserve() {}
  };
  const closes: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "strip_place") return answer();
    if (cmd === "strip_close") closes.push(args);
    return null;
  });
  const el = document.createElement("div");
  el.style.width = "40px";
  el.style.height = "20px";
  document.body.append(el);
  createRoot((dispose) => {
    const m = useMorph(OPEN);
    m.content(el);
    m.schedule();
    return dispose;
  });
  await vi.waitFor(() => expect(closes).toHaveLength(1));
  return closes[0];
}

afterEach(() => {
  document.body.replaceChildren();
  clearMocks();
});

describe("useMorph", () => {
  it("closes on a malformed placement with the sentence the user sees", async () => {
    expect(await place(() => ({ side: "left" }))).toEqual({ problem: "The strip could not be placed." });
  });

  it("closes on a refused placement without a sentence", async () => {
    const args = await place(() => {
      throw new Error("This strip is closed or the size is not valid.");
    });
    expect(args).toEqual({});
  });
});
