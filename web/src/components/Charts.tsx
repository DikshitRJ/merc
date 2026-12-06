/** Plain SVG charts: activity over time, label distribution, p_used over time. */
import type { Kind, Trade } from '../lib/mirror';
import { clock, human } from '../lib/format';

export const KIND_ORDER: Kind[] = ['setBands', 'pullBuySide', 'heartbeat', 'other'];

/** Stacked columns of vault calls per time bucket. */
export function ActivityChart({ trades }: { trades: Trade[] }) {
  if (trades.length === 0) return null;
  const W = 720, H = 160, P = { l: 32, r: 8, t: 8, b: 24 };
  const times = trades.map((t) => t.date.getTime());
  const min = Math.min(...times), max = Math.max(...times);
  const span = Math.max(max - min, 60_000);
  const N = 36;
  const size = span / N;
  const buckets = Array.from({ length: N }, () => ({ setBands: 0, pullBuySide: 0, heartbeat: 0, other: 0 }) as Record<Kind, number>);
  for (const t of trades) buckets[Math.min(N - 1, Math.floor((t.date.getTime() - min) / size))][t.kind]++;
  const peak = Math.max(1, ...buckets.map((b) => KIND_ORDER.reduce((a, k) => a + b[k], 0)));
  const bw = (W - P.l - P.r) / N;
  const y = (v: number) => (v / peak) * (H - P.t - P.b);
  return (
    <figure className="chart">
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={`Vault calls over time, ${trades.length} calls`}>
        <line className="axis" x1={P.l} x2={W - P.r} y1={H - P.b} y2={H - P.b} />
        <text className="tick" x={P.l - 6} y={P.t + 8} textAnchor="end">{peak}</text>
        <text className="tick" x={P.l - 6} y={H - P.b} textAnchor="end">0</text>
        {buckets.map((b, i) => {
          let acc = 0;
          return KIND_ORDER.map((k) => {
            if (!b[k]) return null;
            const h = y(b[k]);
            const r = <rect key={k + i} className={'k-' + k} x={P.l + i * bw + 1} width={Math.max(1, bw - 2)} y={H - P.b - acc - h} height={h} />;
            acc += h;
            return r;
          });
        })}
        <text className="tick" x={P.l} y={H - 6}>{clock(new Date(min))}</text>
        <text className="tick" x={W - P.r} y={H - 6} textAnchor="end">{clock(new Date(max))}</text>
      </svg>
      <figcaption className="legend">
        {KIND_ORDER.map((k) => (
          <span key={k}><i className={'sw k-' + k} aria-hidden="true" />{k}</span>
        ))}
      </figcaption>
    </figure>
  );
}

/** Horizontal bars: how often the judge picked each label. */
export function LabelBars({ counts }: { counts: [string, number][] }) {
  const total = counts.reduce((a, [, n]) => a + n, 0);
  if (!total) return <p className="muted small">No judgments yet.</p>;
  const peak = Math.max(...counts.map(([, n]) => n));
  return (
    <ul className="bars" aria-label="Judgment labels">
      {counts.map(([label, n]) => (
        <li key={label}>
          <span className="bar-label">{human(label)}</span>
          <span className="bar-track"><span className="bar" style={{ transform: `scaleX(${n / peak})` }} /></span>
          <span className="bar-n num">{n}</span>
        </li>
      ))}
    </ul>
  );
}

export interface PPoint {
  date: Date;
  p: number; // ppm
  star?: number | null; // ppm
  kind: 'judgment' | 'pull';
}

/** p_used (and p* where a pull states one) over time, 0 to 100%. */
export function PChart({ points }: { points: PPoint[] }) {
  if (points.length === 0) return <p className="muted small">No confidence readings yet.</p>;
  const W = 520, H = 180, P = { l: 36, r: 8, t: 10, b: 24 };
  const ts = points.map((p) => p.date.getTime());
  const min = Math.min(...ts), max = Math.max(...ts);
  const span = Math.max(max - min, 60_000);
  const x = (d: Date) => P.l + ((d.getTime() - min) / span) * (W - P.l - P.r);
  const y = (ppm: number) => P.t + (1 - ppm / 1_000_000) * (H - P.t - P.b);
  const sorted = [...points].sort((a, b) => a.date.getTime() - b.date.getTime());
  const judg = sorted.filter((p) => p.kind === 'judgment');
  const line = judg.map((p, i) => (i ? 'L' : 'M') + x(p.date).toFixed(1) + ' ' + y(p.p).toFixed(1)).join(' ');
  return (
    <figure className="chart">
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label="p_used over time">
        {[0, 500_000, 1_000_000].map((v) => (
          <g key={v}>
            <line className="gridline" x1={P.l} x2={W - P.r} y1={y(v)} y2={y(v)} />
            <text className="tick" x={P.l - 6} y={y(v) + 4} textAnchor="end">{v / 10_000}%</text>
          </g>
        ))}
        {line && <path className="p-line" d={line} />}
        {sorted.map((p, i) => (
          <g key={i}>
            {p.star != null && <line className="p-star" x1={x(p.date) - 6} x2={x(p.date) + 6} y1={y(p.star)} y2={y(p.star)} />}
            <circle className={p.kind === 'pull' ? 'p-pull' : 'p-dot'} cx={x(p.date)} cy={y(p.p)} r={p.kind === 'pull' ? 4 : 3} />
          </g>
        ))}
        <text className="tick" x={P.l} y={H - 6}>{clock(new Date(min))}</text>
        <text className="tick" x={W - P.r} y={H - 6} textAnchor="end">{clock(new Date(max))}</text>
      </svg>
      <figcaption className="legend">
        <span><i className="sw p-dot" aria-hidden="true" />judgment p_used</span>
        <span><i className="sw p-pull" aria-hidden="true" />pull p_used</span>
        <span><i className="sw p-star" aria-hidden="true" />p* (when stated)</span>
      </figcaption>
    </figure>
  );
}
