/** Vault contract calls, decoded by selector, with an activity chart. */
import { useState } from 'react';
import { hashscan, type Net } from '../config';
import type { Kind, Trade } from '../lib/mirror';
import type { Poll } from '../lib/usePoll';
import { clock, units } from '../lib/format';
import { ActivityChart, KIND_ORDER } from './Charts';
import { Ext } from './Icon';
import { State } from './State';

type Filter = Kind | 'all';

function detail(t: Trade): string {
  if (t.band) {
    if (t.band.amount === 0n) return 'Buy band removed';
    return `Buy ${units(t.band.lower, 8, 5)} to ${units(t.band.upper, 8, 5)}, ${units(t.band.amount, 8, 2)} HBAR`;
  }
  if (t.kind === 'pullBuySide') return 'Buy side pulled';
  if (t.kind === 'heartbeat') return 'Agent alive';
  return t.fn;
}

export default function Trades({ net, poll, vaultId, onTestnet }: { net: Net; poll: Poll<Trade[] | null>; vaultId: string; onTestnet: () => void }) {
  const [filter, setFilter] = useState<Filter>('all');
  const trades = poll.data ?? [];
  const rows = filter === 'all' ? trades : trades.filter((t) => t.kind === filter);

  return (
    <section className="section" aria-labelledby="trades-h">
      <header className="section-head">
        <h2 id="trades-h">Vault calls</h2>
        <p className="muted">The last 100 calls to the vault contract, decoded by function selector.</p>
      </header>
      {!vaultId ? (
        <State kind="empty" title="The mainnet vault is not deployed yet.">
          <p>Bands, pulls and heartbeats appear here once the vault goes live.</p>
          <button type="button" className="btn" onClick={onTestnet}>Show the testnet vault</button>
        </State>
      ) : poll.loading && !poll.data ? (
        <div className="skeleton-rows"><div className="skeleton h-160" />{Array.from({ length: 5 }, (_, i) => <div key={i} className="skeleton h-row" />)}</div>
      ) : !poll.data && poll.error ? (
        <State kind="error" title="The mirror node did not answer.">{poll.error}. The page retries every 30 seconds.</State>
      ) : trades.length === 0 ? (
        <State kind="empty" title="No vault calls yet.">Calls appear here when the agent sets its first band.</State>
      ) : (
        <>
          <ActivityChart trades={trades} />
          <div className="filters" role="group" aria-label="Filter by call">
            {(['all', ...KIND_ORDER] as Filter[]).map((k) => {
              const n = k === 'all' ? trades.length : trades.filter((t) => t.kind === k).length;
              return (
                <button key={k} type="button" className="chip" aria-pressed={filter === k} onClick={() => setFilter(k)}>
                  {k} <span className="num muted">{n}</span>
                </button>
              );
            })}
          </div>
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th scope="col">Time, UTC</th>
                  <th scope="col">Call</th>
                  <th scope="col">Detail</th>
                  <th scope="col">Status</th>
                  <th scope="col" className="r">Gas</th>
                  <th scope="col"><span className="visually-hidden">Link</span></th>
                </tr>
              </thead>
              <tbody>
                {rows.map((t) => (
                  <tr key={t.ts}>
                    <td className="num nowrap">{clock(t.date)}</td>
                    <td><span className={'kind k-' + t.kind}>{t.kind === 'other' ? 'other' : t.kind}</span></td>
                    <td className="detail">{t.kind === 'other' ? <span className="mono">{t.fn}</span> : detail(t)}</td>
                    <td>{t.ok ? <span className="ok">Success</span> : <span className="bad">{t.error}</span>}</td>
                    <td className="num r">{t.gas.toLocaleString('en-US')}</td>
                    <td className="r"><Ext href={hashscan(net, 'transaction', t.ts)}>HashScan</Ext></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}
    </section>
  );
}
