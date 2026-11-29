/**
 * File: strip/payload.ts
 * Purpose: What Rust sends the Transform Text page, checked before the page trusts it: the one event (`strip-open`; a malformed payload is dropped and the window closes instead of drawing garbage) and the answer to each placement (`strip_place`).
 * Contents: Open — the payload; Frame — a placement's answer; GROUPS — the group ids and their labels in list order; asOpen / isFrame — the checks, built from `src/ipc.ts`.
 */
import { isBool, isNum, isStr, listOf, nullable, shaped } from "../ipc";
import type { Side } from "../ui/FloatingCard";
import type { Row } from "./flow";

/** What the page is sent once the text is copied: the session every command carries, the text, its rows and chips and the saved theme. */
export type Open = { session: number; text: string; rows: Row[]; chips: number[]; theme: { theme_family?: string; theme_mode?: string } };

/** Where Rust put the card, in dip (`strip/bounds.rs`): the side of the pointer it is on (it is pinned to the window's edge next to the pointer), the most height any view may take there, and the window's size. */
export type Frame = { side: Side; tall: number; w: number; h: number };

/** The list's groups in the order Rust sorts rows, with the heading each shows. */
export const GROUPS: Record<string, string> = { rule: "Your actions", clean: "Clean up", convert: "Convert", extract: "Extract", ai: "AI" };

/** Whether a value is one row with the right types and a known group. */
const isRow = (v: unknown): v is Row =>
  shaped<Row>(v, { id: isStr, name: isStr, hint: isStr, group: (g) => isStr(g) && g in GROUPS, model: isBool, diff: isBool, result: nullable(isStr) });

/** Whether a value is a finite length of at least 1. */
const isLength = (v: unknown) => isNum(v) && v >= 1;
/** Whether a value is a placement's answer: a known side and finite lengths. Input: whatever `strip_place` answered. Return: the check. */
export const isFrame = (v: unknown): v is Frame => shaped<Frame>(v, { side: (s) => s === "below" || s === "above", tall: isLength, w: isLength, h: isLength });

/** A check for a field that may be missing or a string. */
const optionalStr = (v: unknown) => v === undefined || isStr(v);

/** Whether every field has its type: a positive whole session number, the text, a non-empty row list, a list of chip indexes and the theme keys. */
const isShape = (v: unknown): v is Open =>
  shaped<Open>(v, {
    session: (n) => Number.isSafeInteger(n) && Number(n) > 0,
    text: isStr,
    rows: (r) => listOf(isRow)(r) && r.length > 0,
    chips: listOf((c): c is number => Number.isSafeInteger(c) && Number(c) >= 0),
    theme: (t) => shaped<Open["theme"]>(t, { theme_family: optionalStr, theme_mode: optionalStr }),
  });

/** Checks the open event's payload. Input: whatever arrived. Return: the payload, or null when any part is malformed (an empty row list, or chips that repeat, exceed three or point past the rows, included). */
export function asOpen(v: unknown): Open | null {
  if (!isShape(v)) return null;
  const chipsOk = v.chips.length <= 3 && new Set(v.chips).size === v.chips.length && v.chips.every((c) => c < v.rows.length);
  return chipsOk ? v : null;
}
