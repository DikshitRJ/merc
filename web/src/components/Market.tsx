/** SaucerSwap pool price against the Stader redemption rate. */
import type { Market as M } from '../lib/mirror';
import type { Poll } from '../lib/usePoll';
import { units, NONE } from '../lib/format';
import { State } from './State';

export default function Market({ poll, poolHref, rateHref }: { poll: Poll<M>; poolHref: string; rateHref: string }) {
  const d = poll.data;
  const pool = d?.poolE8 ?? null;
  const rate = d?.rateE8 ?? null;
  const gap = pool != null && rate != null && rate > 0n ? Number(((rate - pool) * 100_000n) / rate) / 10 : null; // bps, 1 dp
  // Scale: 10% below the rate to 2% above it.
  const pos = (v: bigint) => (rate ? Math.min(100, Math.max(0, ((Number((v * 10_000n) / rate) / 10_000 - 0.9) / 0.12) * 100)) : 0);
  return (
    <section className="section" aria-labelledby="market-h">
      <header className="section-head">
        <h2 id="market-h">Market</h2>
        <p className="muted">Merc buys only below the rate. The gap is its margin before fees and risk.</p>
      </header>
      {poll.loading && !d ? (
        <div className="skeleton h-120" />
      ) : !d && poll.error ? (
        <State kind="error" title="Could not read the pool or the rate.">{poll.error}. The page retries every 30 seconds.</State>
      ) : (
        <div className="market">
          <dl className="market-figs">
            <div>
              <dt><a href={poolHref} target="_blank" rel="noreferrer noopener">SaucerSwap V2 pool</a></dt>
              <dd className="num">{pool == null ? NONE : units(pool, 8, 5)} <span className="unit">HBAR per HBARX</span></dd>
            </div>
            <div>
              <dt><a href={rateHref} target="_blank" rel="noreferrer noopener">Stader redemption rate</a></dt>
              <dd className="num">{rate == null ? NONE : units(rate, 8, 5)} <span className="unit">HBAR per HBARX</span></dd>
            </div>
            <div>
              <dt>Gap below the rate</dt>
              <dd className={'num ' + (gap != null && gap > 0 ? 'accent' : '')}>{gap == null ? NONE : gap.toFixed(1)} <span className="unit">bps</span></dd>
            </div>
          </dl>
          {pool != null && rate != null && (
            <div className="gauge" role="img" aria-label={`Pool price ${units(pool, 8, 5)}, rate ${units(rate, 8, 5)}`}>
              <div className="gauge-track" />
              <div className="gauge-gap" style={{ left: `${Math.min(pos(pool), pos(rate))}%`, right: `${100 - Math.max(pos(pool), pos(rate))}%` }} />
              <div className="gauge-mark rate" style={{ left: `${pos(rate)}%` }}><span>R</span></div>
              <div className="gauge-mark pool" style={{ left: `${pos(pool)}%` }}><span>pool</span></div>
              <span className="gauge-end l">−10%</span>
              <span className="gauge-end r">+2%</span>
            </div>
          )}
        </div>
      )}
    </section>
  );
}
