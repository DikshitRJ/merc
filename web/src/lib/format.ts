/** Exact formatting of fixed-point integers (no floats for money) and of times. */

/** Formats an integer amount with `decimals` implied decimals, rounded down to `dp` places. */
export function units(v: bigint, decimals = 8, dp = 2): string {
  const neg = v < 0n;
  const a = neg ? -v : v;
  const base = 10n ** BigInt(decimals);
  const whole = a / base;
  const frac = (a % base).toString().padStart(decimals, '0').slice(0, dp);
  const w = whole.toString().replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  return (neg ? '−' : '') + w + (dp > 0 ? '.' + frac : '');
}

/** Parts per million as a percent string, e.g. 876000 -> "87.6%". */
export const ppm = (v: number | null | undefined, dp = 1) =>
  v == null ? '—' : (v / 10_000).toFixed(dp) + '%';

const rtf = new Intl.RelativeTimeFormat('en', { numeric: 'auto', style: 'short' });

/** Short relative time, e.g. "4 min ago". */
export function ago(d: Date, now = Date.now()): string {
  const s = Math.round((d.getTime() - now) / 1000);
  const abs = Math.abs(s);
  if (abs < 60) return rtf.format(s, 'second');
  if (abs < 3600) return rtf.format(Math.round(s / 60), 'minute');
  if (abs < 86400) return rtf.format(Math.round(s / 3600), 'hour');
  return rtf.format(Math.round(s / 86400), 'day');
}

/** UTC clock time with date, e.g. "6 Dec, 14:36:43". */
export const clock = (d: Date) =>
  d.toLocaleString('en-GB', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false, timeZone: 'UTC' });

/** Shortens a long hex or id for tables. */
export const short = (s: string, head = 6, tail = 4) => (s.length > head + tail + 1 ? s.slice(0, head) + '…' + s.slice(-tail) : s);

/** Labels like "forced_liquidation" to "forced liquidation". */
export const human = (s: string) => s.replace(/_/g, ' ');

export const NONE = '—';
