/** Merc public dashboard: explainer, figures, vault calls, HCS feeds and market. */
import { useCallback, useEffect, useMemo, useState } from 'react';
import { CONFIG, REPO, SHOWCASE, TOPIC_ORDER, hashscan, type Net, type TopicKey } from './config';
import { balance, callValue, market, topicMessages, vaultState, vaultTrades } from './lib/mirror';
import { usePoll } from './lib/usePoll';
import { ago, units, NONE } from './lib/format';
import Explainer from './components/Explainer';
import Stats, { hbar, type Stat } from './components/Stats';
import Trades from './components/Trades';
import Feeds, { type Topics } from './components/Feeds';
import Market from './components/Market';
import ProofTrade from './components/ProofTrade';
import Api from './components/Api';
import { Ext, GitHubIcon } from './components/Icon';

function readUrl(): { net: Net; tab: TopicKey } {
  const q = new URLSearchParams(location.search);
  const net = q.get('net') === 'testnet' ? 'testnet' : 'mainnet';
  const t = q.get('feed') as TopicKey;
  return { net, tab: TOPIC_ORDER.includes(t) ? t : 'decisions' };
}

export default function App() {
  const [{ net, tab }, setNav] = useState(readUrl);
  const cfg = CONFIG[net];

  const go = useCallback((next: Partial<{ net: Net; tab: TopicKey }>) => {
    setNav((cur) => {
      const s = { ...cur, ...next };
      const q = new URLSearchParams();
      if (s.net !== 'mainnet') q.set('net', s.net);
      if (s.tab !== 'decisions') q.set('feed', s.tab);
      history.replaceState(null, '', q.toString() ? '?' + q : location.pathname);
      return s;
    });
  }, []);

  useEffect(() => {
    const on = () => setNav(readUrl());
    window.addEventListener('popstate', on);
    return () => window.removeEventListener('popstate', on);
  }, []);

  const vault = usePoll('vault' + net, (s) => vaultState(cfg, s));
  const trades = usePoll('trades' + net, (s) => vaultTrades(cfg, s));
  const agentBal = usePoll('agent' + net, (s) => balance(cfg, cfg.agent, s));
  const mkt = usePoll('market' + net, (s) => market(cfg, s));
  const topics = usePoll<Topics>('topics' + net, async (s) => {
    const keys = TOPIC_ORDER.filter((t) => cfg.topics[t]);
    const res = await Promise.allSettled(keys.map((t) => topicMessages(cfg, cfg.topics[t], s)));
    const out: Topics = {};
    keys.forEach((t, i) => {
      const r = res[i];
      out[t] = r.status === 'fulfilled' ? r.value : { error: (r.reason as Error)?.message ?? 'Request failed' };
    });
    if (keys.length && res.every((r) => r.status === 'rejected')) throw new Error('No topic could be read');
    return out;
  });

  const [, tick] = useState(0);
  useEffect(() => {
    const id = window.setInterval(() => tick((n) => n + 1), 10_000);
    return () => window.clearInterval(id);
  }, []);

  const stats = useMemo<Stat[]>(() => {
    const noVault = !cfg.vault;
    const v = vault.data;
    const nav = v ? callValue(v.nav) : null;
    const sp = v ? callValue(v.sharePrice) : null;
    const navErr = v && !v.nav.ok ? v.nav.error : null;
    const t = trades.data ?? [];
    const okOf = (k: string) => t.filter((x) => x.kind === k && x.ok).length;
    const msgs = Object.values(topics.data ?? {}).flatMap((d) => (Array.isArray(d) ? d : []));
    const ticks = new Set<string>();
    for (const m of msgs) {
      const id = m.body.tick_id ?? m.body.judgment?.tick_id ?? m.body.card?.tick_id;
      if (id) ticks.add(id);
    }
    const ledger = topics.data?.ledger;
    const spendMicros = Array.isArray(ledger) ? ledger.reduce((a, m) => a + BigInt(m.body.total_usd_micros ?? 0), 0n) : 0n;
    const pnlMsg = Array.isArray(ledger) ? ledger.find((m) => m.body.net_pnl_tinybars != null || m.body.pnl_tinybars != null) : undefined;
    const pnl = pnlMsg ? BigInt(pnlMsg.body.net_pnl_tinybars ?? pnlMsg.body.pnl_tinybars) : nav != null && sp != null && sp > 0n ? nav - (nav * 100_000_000n) / sp : null;
    const vaultLoading = vault.loading && !v;
    const unavailable = (e: string | null) => (e ? <>Vault returns <span className="mono">{e}</span></> : undefined);
    return [
      noVault
        ? { label: 'Vault NAV', value: 'Not deployed', muted: true, note: 'Mainnet vault launches later' }
        : { label: 'Vault NAV', value: nav == null ? 'Unavailable' : hbar(nav), unit: nav == null ? undefined : 'HBAR', muted: nav == null, loading: vaultLoading, note: unavailable(navErr) },
      noVault
        ? { label: 'Share price', value: NONE, muted: true, note: 'mHBAR, par 1.00' }
        : { label: 'Share price', value: sp == null ? 'Unavailable' : units(sp, 8, 4), unit: sp == null ? undefined : 'HBAR', muted: sp == null, loading: vaultLoading, note: sp == null ? unavailable(v && !v.sharePrice.ok ? v.sharePrice.error : null) : 'per mHBAR, par 1.00' },
      {
        label: 'Net P&L',
        value: pnl == null ? NONE : (pnl > 0n ? '+' : '') + hbar(pnl),
        unit: pnl == null ? undefined : 'HBAR',
        muted: pnl == null,
        loading: !noVault && vaultLoading,
        note: (pnlMsg ? 'from the ledger topic' : pnl != null ? 'NAV over par value of shares' : noVault ? 'after the vault launches' : 'needs NAV') + (spendMicros > 0n ? `, model spend $${units(spendMicros, 6, 2)}` : ''),
      },
      { label: 'Bands placed', value: noVault ? NONE : okOf('setBands'), muted: noVault, loading: !noVault && trades.loading && !trades.data, note: 'successful setBands' },
      { label: 'Pulls', value: noVault ? NONE : okOf('pullBuySide'), muted: noVault, loading: !noVault && trades.loading && !trades.data, note: 'buy side pulled' },
      { label: 'Ticks', value: TOPIC_ORDER.some((k) => cfg.topics[k]) ? ticks.size : NONE, muted: !ticks.size, loading: topics.loading && !topics.data && TOPIC_ORDER.some((k) => cfg.topics[k]), note: 'distinct tick ids on HCS' },
      { label: 'Agent balance', value: hbar(agentBal.data ?? null), unit: agentBal.data != null ? 'HBAR' : undefined, loading: agentBal.loading && agentBal.data == null, note: agentBal.error && agentBal.data == null ? 'mirror node did not answer' : 'pays fees and gas' },
    ];
  }, [cfg, vault, trades, topics, agentBal]);

  const updated = [vault.at, trades.at, topics.at, agentBal.at].filter(Boolean).sort((a, b) => b!.getTime() - a!.getTime())[0];
  const failing = [vault, trades, topics, agentBal, mkt].some((p) => p.error);
  const toTestnet = () => go({ net: 'testnet' });

  return (
    <>
      <header className="topbar">
        <div className="container topbar-in">
          <a className="wordmark" href="/" aria-label="Merc home">merc</a>
          <nav className="ids" aria-label="Merc on HashScan">
            {cfg.vault ? <Ext href={hashscan(net, 'contract', cfg.vault)}>Vault</Ext> : <span className="muted">Vault not deployed</span>}
            <Ext href={hashscan(net, 'account', cfg.agent)}>Agent</Ext>
            <Ext href={hashscan(net, 'account', cfg.guardian)}>Guardian</Ext>
            <a className="ext" href="#api">API</a>
          </nav>
          <a className="btn-outline" href={SHOWCASE} target="_blank" rel="noreferrer noopener">
            <span>ETHGlobal showcase</span>
          </a>
          <a className="btn-outline" href={REPO} target="_blank" rel="noreferrer noopener">
            <GitHubIcon />
            <span>GitHub</span>
          </a>
          <div className="seg" role="group" aria-label="Network">
            {(['mainnet', 'testnet'] as Net[]).map((n) => (
              <button key={n} type="button" aria-pressed={net === n} onClick={() => go({ net: n })}>{n}</button>
            ))}
          </div>
        </div>
      </header>

      <main className="container">
        <Explainer />

        <section className="section" aria-labelledby="stats-h">
          <header className="section-head row">
            <h2 id="stats-h">Vault on {net}</h2>
            <p className="muted small live" aria-live="polite">
              {failing ? 'Some reads failed, retrying. ' : ''}
              {updated ? <>Updated {ago(updated)}, every 30 s</> : 'Loading from the mirror node'}
            </p>
          </header>
          <Stats stats={stats} />
          {cfg.vault && (
            <p className="vault-links small">
              <Ext href={hashscan(net, 'contract', cfg.vault)}>Vault contract <span className="mono">{cfg.vault}</span></Ext>
              <Ext href={hashscan(net, 'contract', cfg.vaultEvm)}>EVM <span className="mono">{cfg.vaultEvm.slice(0, 10)}…{cfg.vaultEvm.slice(-6)}</span></Ext>
              {cfg.shareToken && <Ext href={hashscan(net, 'token', cfg.shareToken)}>mHBAR share token <span className="mono">{cfg.shareToken}</span></Ext>}
            </p>
          )}
        </section>

        <ProofTrade />
        <Trades net={net} poll={trades} vaultId={cfg.vault} onTestnet={toTestnet} />
        <Feeds net={net} cfg={cfg} poll={topics} tab={tab} setTab={(t) => go({ tab: t })} onTestnet={toTestnet} />
        <Market poll={mkt} poolHref={hashscan(net, 'contract', cfg.pool)} rateHref={hashscan(net, 'contract', cfg.stader || cfg.staderEvm)} />
        <Api />
      </main>

      <footer className="footer">
        <div className="container footer-in">
          <p>Read-only. Every figure comes from the public Hedera mirror node in your browser.</p>
          <nav className="footer-links" aria-label="Accounts and contracts on HashScan">
            <Ext href={hashscan(net, 'account', cfg.agent)}>Agent <span className="mono">{cfg.agent}</span></Ext>
            <Ext href={hashscan(net, 'account', cfg.guardian)}>Guardian <span className="mono">{cfg.guardian}</span></Ext>
            {cfg.vault && <Ext href={hashscan(net, 'contract', cfg.vault)}>Vault <span className="mono">{cfg.vault}</span></Ext>}
            <Ext href={hashscan(net, 'token', cfg.hbarx)}>HBARX <span className="mono">{cfg.hbarx}</span></Ext>
            <Ext href={hashscan(net, 'contract', cfg.pool)}>SaucerSwap pool <span className="mono">{cfg.pool}</span></Ext>
            <Ext href={hashscan(net, 'contract', cfg.stader || cfg.staderEvm)}>Stader <span className="mono">{cfg.stader || cfg.staderEvm.slice(0, 10) + '…'}</span></Ext>
            <Ext href={REPO}>GitHub</Ext>
            <Ext href={SHOWCASE}>ETHGlobal showcase</Ext>
            <a className="ext" href="#api">API for agents</a>
          </nav>
        </div>
      </footer>
    </>
  );
}
