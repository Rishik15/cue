/**
 * File: strip/place.ts
 * Purpose: The page's side of the Transform Text card's place: Rust places the card and its window from each measured card size (`strip/bounds.rs`, through the one placement rule at the pointer), so the page keeps only the margin it draws the card at, the width of the list and result, and which card sizes one view change asks for. Pure, so it is tested without the DOM.
 * Contents: MARGIN, PANEL; Side; steps — the card sizes one view change asks for.
 */
import type { Box, Side } from "../ui/FloatingCard";

export type { Side };

/** The transparent margin round the card, in dip, so the card's hairline never falls on a rounded window edge; a whole number of physical pixels at every common scale (`MARGIN` in `strip/bounds.rs`). */
export const MARGIN = 16;
/** The narrowest the list and result views are (they take the strip's width when it is wider). */
export const PANEL = 380;

/** The card sizes one view change asks the window for, in order: the larger of the old and new card while the card eases (only when that is more than the new card), then the new card. Input: the card it eases from (none on the first placement) and the new card. Return: the sizes. */
export function steps(before: Box | undefined, next: Box): Box[] {
  if (!before) return [next];
  const span = { w: Math.max(before.w, next.w), h: Math.max(before.h, next.h) };
  return span.w === next.w && span.h === next.h ? [next] : [span, next];
}
