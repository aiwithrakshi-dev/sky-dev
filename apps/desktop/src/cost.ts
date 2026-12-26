import type { Totals } from "./ipc";

/** In words for the user. */
export function cost(totals: Totals) {
  if (totals.requests > 0 && totals.requests === totals.unpricedRequests) return "Not known";
  const dollars = totals.nanodollars / 1e9;
  if (dollars > 0 && dollars < 0.0001) return "Under $0.0001";
  return `$${dollars.toFixed(dollars === 0 || dollars >= 0.1 ? 2 : 4)}`;
}
