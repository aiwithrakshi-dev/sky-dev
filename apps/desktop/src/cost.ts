import type { Totals } from "./ipc";

/** "0:42", and "1:02:05" for more than an hour. */
export function duration(seconds: number) {
  const two = (part: number) => part.toString().padStart(2, "0");
  const [hours, minutes] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60];
  const rest = two(seconds % 60);
  return hours > 0
    ? `${hours.toString()}:${two(minutes)}:${rest}`
    : `${minutes.toString()}:${rest}`;
}

/** "12.4k" */
export const short = (count: number) =>
  count < 1000 ? count.toString() : `${(count / 1000).toFixed(count < 100_000 ? 1 : 0)}k`;

export const counted = (count: number, one: string) =>
  `${count.toString()} ${one}${count === 1 ? "" : "s"}`;

/** In words for the user. */
export function cost(totals: Totals) {
  if (totals.requests > 0 && totals.requests === totals.unpricedRequests) return "Not known";
  const dollars = totals.nanodollars / 1e9;
  if (dollars > 0 && dollars < 0.0001) return "Under $0.0001";
  return `$${dollars.toFixed(dollars === 0 || dollars >= 0.1 ? 2 : 4)}`;
}
