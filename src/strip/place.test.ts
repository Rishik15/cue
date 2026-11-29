/**
 * File: strip/place.test.ts
 * Purpose: Protect which card sizes one view change asks Rust for (the larger card while easing, then the new card). Where the card and window go, and that the card never moves through strip, list, result, list, strip at every scale and screen edge, is tested in Rust (`strip/tests.rs`).
 * Contents: cases for steps.
 */
import { describe, expect, it } from "vitest";
import { steps } from "./place";

describe("steps", () => {
  it("asks for the larger card while easing, then the new card; a pure grow asks once", () => {
    expect(steps(undefined, { w: 300, h: 36 })).toEqual([{ w: 300, h: 36 }]);
    expect(steps({ w: 430, h: 36 }, { w: 380, h: 300 })).toEqual([{ w: 430, h: 300 }, { w: 380, h: 300 }]);
    expect(steps({ w: 380, h: 36 }, { w: 380, h: 300 })).toEqual([{ w: 380, h: 300 }]);
  });
});
