/** Headline figures: vault value, share price, P&L, activity counts, agent balance. */
import type { ReactNode } from 'react';
import { units, NONE } from '../lib/format';

export interface Stat {
  label: string;
  value: ReactNode;
  unit?: string;
  note?: ReactNode;
  loading?: boolean;
  muted?: boolean;
}

export default function Stats({ stats }: { stats: Stat[] }) {
  return (
    <dl className="stats">
      {stats.map((s) => (
        <div key={s.label} className="stat">
          <dt>{s.label}</dt>
          <dd>
            {s.loading ? (
              <span className="skeleton h-value" aria-label="Loading" />
            ) : (
              <span className={'value num' + (s.muted ? ' value-muted' : '')}>
                {s.value}
                {s.unit && <span className="unit">{s.unit}</span>}
              </span>
            )}
            {s.note && <span className="note">{s.note}</span>}
          </dd>
        </div>
      ))}
    </dl>
  );
}

export const hbar = (v: bigint | null | undefined, dp = 2) => (v == null ? NONE : units(v, 8, dp));
