/** HCS topic feeds: one tab per configured topic, decoded and summarised. */
import { useMemo, useState } from 'react';
import { TOPIC_ORDER, hashscan, type Net, type NetConfig, type TopicKey } from '../config';
import type { HcsMessage } from '../lib/mirror';
import type { Poll } from '../lib/usePoll';
import { clock, human, units, ppm, NONE } from '../lib/format';
import { Ext, ChevronIcon } from './Icon';
import { LabelBars, PChart, type PPoint } from './Charts';
import { State } from './State';

export type Topics = Partial<Record<TopicKey, HcsMessage[] | { error: string }>>;

const big = (v: unknown) => (typeof v === 'number' || typeof v === 'string' ? BigInt(v) : null);
const hbar = (v: unknown, dp = 4) => {
  const b = big(v);
  return b == null ? NONE : units(b, 8, dp);
};
const val = (x: any) => (x && typeof x === 'object' && 'value' in x ? x.value : x);

/** One readable line for a message, by schema. */
export function summary(m: HcsMessage): { head: string; facts: [string, string][] } {
  const b = m.body;
  switch (m.schema) {
    case 'merc.judgment.v1': {
      const j = b.judgment ?? {};
      return {
        head: human(j.label ?? 'unknown'),
        facts: [
          ['p used', ppm(j.p_used)],
          ['p raw', ppm(j.p_raw)],
          ['second look', j.second_look ? 'yes' : 'no'],
        ],
      };
    }
    case 'merc.pull.v1':
      return {
        head: 'Pulled the buy side: ' + human(b.label ?? 'unknown'),
        facts: [
          ['p used', ppm(b.p_used_ppm)],
          ['p*', b.p_star_ppm == null ? 'not set' : ppm(b.p_star_ppm)],
          ['token', b.token ?? NONE],
        ],
      };
    case 'merc.card.v1': {
      const c = b.card ?? {};
      const plan = b.plan ?? {};
      const buy = (plan.bands ?? []).find((x: any) => x.side === 'buy');
      const facts: [string, string][] = [['p used', ppm(c.p_used)]];
      if (buy) facts.push(['buy band', hbar(val(buy.lower)) + ' to ' + hbar(val(buy.upper))], ['size', hbar(val(buy.amount), 2) + ' HBAR']);
      if (plan.expected_profit) facts.push(['expected', hbar(val(plan.expected_profit)) + ' HBAR']);
      if (plan.loss_bound) facts.push(['loss bound', hbar(val(plan.loss_bound)) + ' HBAR']);
      if (plan.exit_route) facts.push(['exit', plan.exit_route]);
      return { head: 'Card: ' + human(c.label ?? 'unknown'), facts };
    }
    case 'merc.fail.v1':
      return { head: 'Tick failed: ' + (b.reason ?? 'no reason given'), facts: [['attempts', String(b.attempts ?? NONE)]] };
    case 'merc.payments.v1':
      return {
        head: `${b.count ?? 0} model payments`,
        facts: [['total', b.total_usd_micros != null ? '$' + units(BigInt(b.total_usd_micros), 6, 4) : NONE]],
      };
    default:
      return { head: m.schema, facts: Object.keys(b).slice(0, 4).map((k) => [k, typeof b[k] === 'object' ? '{…}' : String(b[k])]) };
  }
}

function Row({ m, net }: { m: HcsMessage; net: Net }) {
  const s = summary(m);
  return (
    <li className="msg">
      <details>
        <summary>
          <span className="m-seq num">{m.seq}</span>
          <time className="m-time num" dateTime={m.date.toISOString()}>{clock(m.date)}</time>
          <span className="m-schema mono">{m.schema}</span>
          <span className="m-main">
            <span className="m-head">{s.head}</span>
            <span className="m-facts">
              {s.facts.map(([k, v]) => (
                <span key={k}><span className="muted">{k}</span> <span className="num">{v}</span></span>
              ))}
            </span>
          </span>
          <ChevronIcon />
        </summary>
        <div className="m-raw">
          <pre>{JSON.stringify(m.json, null, 2)}</pre>
          <Ext href={hashscan(net, 'transaction', m.ts)}>Message {m.seq} on HashScan</Ext>
          {m.chunks > 1 && <span className="muted small">Reassembled from {m.chunks} chunks.</span>}
        </div>
      </details>
    </li>
  );
}

interface Props {
  net: Net;
  cfg: NetConfig;
  poll: Poll<Topics>;
  tab: TopicKey;
  setTab: (t: TopicKey) => void;
  onTestnet: () => void;
}

export default function Feeds({ net, cfg, poll, tab, setTab, onTestnet }: Props) {
  const live = TOPIC_ORDER.filter((t) => cfg.topics[t]);
  const hidden = TOPIC_ORDER.filter((t) => !cfg.topics[t]);
  const current = live.includes(tab) ? tab : live[0];
  const [limit, setLimit] = useState(25);

  const { counts, points } = useMemo(() => {
    const judg = poll.data?.judgments;
    const dec = poll.data?.decisions;
    const counts = new Map<string, number>();
    const points: PPoint[] = [];
    if (Array.isArray(judg))
      for (const m of judg) {
        const j = m.body.judgment;
        if (!j) continue;
        counts.set(j.label, (counts.get(j.label) ?? 0) + 1);
        if (j.p_used != null) points.push({ date: m.date, p: j.p_used, kind: 'judgment' });
      }
    if (Array.isArray(dec))
      for (const m of dec)
        if (m.schema === 'merc.pull.v1' && m.body.p_used_ppm != null)
          points.push({ date: m.date, p: m.body.p_used_ppm, star: m.body.p_star_ppm, kind: 'pull' });
    return { counts: [...counts.entries()].sort((a, b) => b[1] - a[1]), points };
  }, [poll.data]);

  return (
    <section className="section" aria-labelledby="feeds-h">
      <header className="section-head">
        <h2 id="feeds-h">Consensus feeds</h2>
        <p className="muted">Messages Merc posts to Hedera HCS, newest first. Open a row for the raw JSON.</p>
      </header>

      {live.length === 0 ? (
        <State kind="empty" title="The mainnet topics are not created yet.">
          <p>Merc creates its decision, judgment, ledger, playbook and ops topics at mainnet launch.</p>
          <button type="button" className="btn" onClick={onTestnet}>Show the testnet feeds</button>
        </State>
      ) : (
        <>
          <div className="feed-charts">
            <div>
              <h3>Judge labels</h3>
              {poll.loading && !poll.data ? <div className="skeleton h-120" /> : <LabelBars counts={counts} />}
            </div>
            <div>
              <h3>Confidence over time</h3>
              {poll.loading && !poll.data ? <div className="skeleton h-180" /> : <PChart points={points} />}
            </div>
          </div>

          <div className="tabs" role="tablist" aria-label="Topics">
            {live.map((t) => {
              const d = poll.data?.[t];
              const n = Array.isArray(d) ? d.length : null;
              return (
                <button key={t} role="tab" type="button" aria-selected={t === current} aria-controls="feed-panel" id={'tab-' + t} className="tab" onClick={() => { setTab(t); setLimit(25); }}>
                  {t}
                  {n != null && <span className="tab-n num">{n}</span>}
                </button>
              );
            })}
          </div>
          <p className="topic-links small">
            {live.map((t) => (
              <Ext key={t} href={hashscan(net, 'topic', cfg.topics[t])}>{t} <span className="mono">{cfg.topics[t]}</span></Ext>
            ))}
          </p>
          {hidden.length > 0 && <p className="muted small">Not created on {net} yet: {hidden.join(', ')}.</p>}

          <div id="feed-panel" role="tabpanel" aria-labelledby={'tab-' + current}>
            {(() => {
              const d = poll.data?.[current];
              if (poll.loading && !poll.data) return <div className="skeleton-rows">{Array.from({ length: 6 }, (_, i) => <div key={i} className="skeleton h-row" />)}</div>;
              if (!d && poll.error) return <State kind="error" title="The mirror node did not answer.">{poll.error}. The page retries every 30 seconds.</State>;
              if (d && !Array.isArray(d)) return <State kind="error" title={`Could not read the ${current} topic.`}>{d.error}. The page retries every 30 seconds.</State>;
              if (!d || d.length === 0)
                return (
                  <State kind="empty" title={`No messages on the ${current} topic yet.`}>
                    {current === 'ledger' ? 'Merc posts its model payments here after each tick that pays for a model call.' : current === 'playbook' ? 'Merc posts lessons here after it reviews closed trades.' : 'Messages appear here as Merc posts them.'}
                  </State>
                );
              return (
                <>
                  <ol className="msgs">
                    {d.slice(0, limit).map((m) => <Row key={m.seq} m={m} net={net} />)}
                  </ol>
                  {d.length > limit && (
                    <button type="button" className="btn-quiet more" onClick={() => setLimit((l) => l + 25)}>
                      Show 25 more of {d.length}
                    </button>
                  )}
                </>
              );
            })()}
          </div>
        </>
      )}
    </section>
  );
}
