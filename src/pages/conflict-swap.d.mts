import type { ListEntry } from "../types";

export function conflictSwapOrder(
  entries: readonly ListEntry[],
  winner: string,
  loser: string,
): string[];
