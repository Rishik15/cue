/**
 * File: strip/payload.test.ts
 * Purpose: Protect the checks on what Rust sends: a good open event passes whole, and each kind of malformed one (bad session, no rows, a row of the wrong shape (a missing diff policy included) or unknown group, chips out of range or repeated, a theme of the wrong type) is refused; a placement's answer passes only with a known side and finite lengths.
 * Contents: cases for asOpen and isFrame.
 */
import { describe, expect, it } from "vitest";
import { asOpen, isFrame } from "./payload";

const GOOD = {
  session: 3,
  text: "hello",
  rows: [{ id: "action:upper_case", name: "Uppercase", hint: "Convert to capital letters", group: "convert", model: false, diff: false, result: "HELLO" }],
  chips: [0],
  theme: { theme_family: "github", theme_mode: "Dark" },
};

describe("asOpen", () => {
  it("accepts a well-formed payload, with or without saved theme keys", () => {
    expect(asOpen(GOOD)).toEqual(GOOD);
    expect(asOpen({ ...GOOD, theme: {} })).not.toBeNull();
  });

  it("refuses each malformed part", () => {
    const row = GOOD.rows[0];
    const bad = [
      null,
      { ...GOOD, session: 0 },
      { ...GOOD, session: 1.5 },
      { ...GOOD, text: 5 },
      { ...GOOD, rows: [] },
      { ...GOOD, rows: [{ ...row, group: "selected" }] },
      { ...GOOD, rows: [{ ...row, result: 3 }] },
      { ...GOOD, rows: [{ ...row, diff: undefined }] },
      { ...GOOD, chips: [1] },
      { ...GOOD, chips: [0, 0] },
      { ...GOOD, theme: { theme_mode: 1 } },
    ];
    for (const b of bad) expect(asOpen(b)).toBeNull();
  });
});

describe("isFrame", () => {
  it("accepts a side of the pointer with finite lengths and refuses anything else", () => {
    const good = { side: "above", tall: 360, w: 332, h: 392 };
    expect(isFrame(good)).toBe(true);
    for (const bad of [null, { ...good, side: "left" }, { ...good, tall: Number.NaN }, { ...good, w: 0 }, { ...good, h: "392" }, { side: "below" }]) {
      expect(isFrame(bad)).toBe(false);
    }
  });
});
