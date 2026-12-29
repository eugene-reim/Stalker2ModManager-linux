/**
 * Pure ordering helper for conflict swaps. Plain ESM so Node tests can import
 * it directly; TypeScript declarations live in conflict-swap.d.mts.
 */

/**
 * Returns the full entry ID order after moving the losing mod immediately
 * after the winning mod. Separators stay in the combined list; only the loser
 * changes position.
 */
export function conflictSwapOrder(entries, winner, loser) {
  const ids = entries.map((entry) => entry.id);
  if (!winner || !loser || winner === loser) return ids;
  const winnerIndex = ids.indexOf(winner);
  const loserIndex = ids.indexOf(loser);
  if (winnerIndex === -1 || loserIndex === -1) return ids;
  ids.splice(loserIndex, 1);
  const insertAt = ids.indexOf(winner) + 1;
  ids.splice(insertAt, 0, loser);
  return ids;
}
