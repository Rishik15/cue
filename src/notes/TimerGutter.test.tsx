/**
 * File: notes/TimerGutter.test.tsx
 * Purpose: Protect keyboard use of the timer strip: it takes Tab focus and Enter or Space pauses it, like a click, then hands the keyboard back.
 * Contents: cases for TimerGutter.
 */
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TimerGutter, type Clock } from "./TimerGutter";

const clock: Clock = { kind: "countdown", groups: ["05", "00"], scale: "", frac: 0.5, rounds: "", paused: false, state: "running" };
let stop: (() => void) | undefined;
afterEach(() => { stop?.(); document.body.innerHTML = ""; });

/** Renders the strip with pause spies. Return: the strip element and the spies. */
function mount() {
  const onPause = vi.fn();
  const onKeyPause = vi.fn();
  const root = document.body.appendChild(document.createElement("div"));
  stop = render(() => <TimerGutter clock={clock} onPause={onPause} onKeyPause={onKeyPause} onStop={() => undefined} />, root);
  return { strip: root.querySelector<HTMLElement>("[role=button]")!, onPause, onKeyPause };
}

describe("TimerGutter keyboard", () => {
  it("is reachable with Tab", () => {
    expect(mount().strip.tabIndex).toBe(0);
  });

  it("pauses on Enter and Space and gives the keyboard back, not on other keys", () => {
    const { strip, onPause, onKeyPause } = mount();
    for (const key of ["Enter", " ", "a"]) strip.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    expect(onPause).toHaveBeenCalledTimes(2);
    expect(onKeyPause).toHaveBeenCalledTimes(2);
  });
});
