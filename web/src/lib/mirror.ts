/** Mirror node reads: contract results, HCS topics, eth_call, balances, pool price. */
import { FUNCTIONS, ERRORS } from '../selectors';
import { evmOf, type NetConfig } from '../config';

async function get<T>(url: string, signal?: AbortSignal): Promise<T> {
  const r = await fetch(url, { signal });
  if (!r.ok) throw new Error(`Mirror node returned ${r.status}`);
  return r.json() as Promise<T>;
}

export type CallResult = { ok: true; data: string } | { ok: false; error: string };

/** Read-only call through the mirror node. A revert comes back as the decoded error name. */
export async function ethCall(cfg: NetConfig, to: string, data: string, signal?: AbortSignal): Promise<CallResult> {
  const r = await fetch(cfg.mirror + '/contracts/call', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ to, data, estimate: false, block: 'latest' }),
    signal,
  });
  const j = await r.json();
  if (j.result) return { ok: true, data: j.result };
  const msg = j._status?.messages?.[0];
  const sel = String(msg?.data ?? '').slice(0, 10);
  return { ok: false, error: ERRORS[sel] ?? msg?.message ?? 'Call failed' };
}

const word = (hex: string, i: number) => BigInt('0x' + (hex.slice(2 + i * 64, 2 + (i + 1) * 64) || '0'));

export interface VaultState {
  nav: CallResult;
  sharePrice: CallResult;
}

export async function vaultState(cfg: NetConfig, signal?: AbortSignal): Promise<VaultState | null> {
  if (!cfg.vaultEvm) return null;
  const [nav, sharePrice] = await Promise.all([
    ethCall(cfg, cfg.vaultEvm, '0xc1590cd7', signal),
    ethCall(cfg, cfg.vaultEvm, '0x87269729', signal),
  ]);
  return { nav, sharePrice };
}

export const callValue = (c: CallResult) => (c.ok ? word(c.data, 0) : null);

export type Kind = 'setBands' | 'pullBuySide' | 'heartbeat' | 'other';

export interface Trade {
  ts: string;
  date: Date;
  kind: Kind;
  fn: string;
  ok: boolean;
  error: string | null;
  gas: number;
  hash: string;
  band?: { lower: bigint; upper: bigint; amount: bigint; sellAmount: bigint };
}

interface RawResult {
  timestamp: string;
  function_parameters: string;
  error_message: string | null;
  gas_used: number;
  hash: string;
}

const KINDS: Record<string, Kind> = {
  '0x352c72ad': 'setBands',
  '0x90b6e29b': 'pullBuySide',
  '0x3defb962': 'heartbeat',
};

function decodeError(e: string | null): string | null {
  if (e == null) return null;
  if (e === '0x' || e === '') return 'Reverted';
  const sel = e.slice(0, 10);
  if (ERRORS[sel]) return ERRORS[sel];
  return /^0x[0-9a-f]*$/i.test(e) ? 'Reverted ' + sel : e;
}

export async function vaultTrades(cfg: NetConfig, signal?: AbortSignal): Promise<Trade[] | null> {
  if (!cfg.vault) return null;
  const j = await get<{ results: RawResult[] }>(`${cfg.mirror}/contracts/${cfg.vault}/results?order=desc&limit=100`, signal);
  return j.results.map((r) => {
    const p = r.function_parameters ?? '0x';
    const sel = p.slice(0, 10);
    const kind = KINDS[sel] ?? 'other';
    const t: Trade = {
      ts: r.timestamp,
      date: new Date(Number(r.timestamp.split('.')[0]) * 1000),
      kind,
      fn: FUNCTIONS[sel] ?? (p === '0x' ? 'transfer' : sel),
      ok: r.error_message == null,
      error: decodeError(r.error_message),
      gas: r.gas_used,
      hash: r.hash,
    };
    if (kind === 'setBands' && p.length >= 10 + 64 * 8) {
      const body = '0x' + p.slice(10);
      t.band = { lower: word(body, 1), upper: word(body, 2), amount: word(body, 3), sellAmount: word(body, 6) };
    }
    return t;
  });
}

export interface HcsMessage {
  seq: number;
  ts: string;
  date: Date;
  chunks: number;
  schema: string;
  json: unknown;
  body: Record<string, any>;
}

interface RawMsg {
  consensus_timestamp: string;
  message: string;
  sequence_number: number;
  chunk_info: { number: number; total: number; initial_transaction_id: { transaction_valid_start: string } } | null;
}

function b64(s: string): string {
  const bin = atob(s);
  return new TextDecoder().decode(Uint8Array.from(bin, (c) => c.charCodeAt(0)));
}

export async function topicMessages(cfg: NetConfig, id: string, signal?: AbortSignal): Promise<HcsMessage[]> {
  const j = await get<{ messages: RawMsg[] }>(`${cfg.mirror}/topics/${id}/messages?order=desc&limit=100`, signal);
  const groups = new Map<string, RawMsg[]>();
  for (const m of j.messages) {
    const key = m.chunk_info && m.chunk_info.total > 1 ? 'c' + m.chunk_info.initial_transaction_id.transaction_valid_start : m.consensus_timestamp;
    const g = groups.get(key) ?? [];
    g.push(m);
    groups.set(key, g);
  }
  const out: HcsMessage[] = [];
  for (const g of groups.values()) {
    g.sort((a, b) => (a.chunk_info?.number ?? 1) - (b.chunk_info?.number ?? 1));
    const total = g[0].chunk_info?.total ?? 1;
    if (g.length < total) continue; // the first chunks fell outside this page
    const last = g[g.length - 1];
    const raw = g.map((m) => b64(m.message)).join('');
    let json: any = null;
    try {
      json = JSON.parse(raw);
    } catch {
      json = null;
    }
    out.push({
      seq: last.sequence_number,
      ts: last.consensus_timestamp,
      date: new Date(Number(last.consensus_timestamp.split('.')[0]) * 1000),
      chunks: total,
      schema: json?.schema ?? (json ? 'json' : 'text'),
      json: json ?? raw,
      body: (json?.body ?? json ?? {}) as Record<string, any>,
    });
  }
  return out.sort((a, b) => b.seq - a.seq);
}

export async function balance(cfg: NetConfig, id: string, signal?: AbortSignal): Promise<bigint> {
  const j = await get<{ balance: { balance: number } }>(`${cfg.mirror}/accounts/${id}?transactions=false`, signal);
  return BigInt(j.balance.balance);
}

export interface Market {
  poolE8: bigint | null;
  rateE8: bigint | null;
}

const Q192 = 2n ** 192n;

/** SaucerSwap V2 pool price (HBAR per HBARX, 1e8) and the Stader redemption rate (1e8). */
export async function market(cfg: NetConfig, signal?: AbortSignal): Promise<Market> {
  const pool = evmOf(cfg.pool);
  const [slot0, token0, rate] = await Promise.all([
    ethCall(cfg, pool, '0x3850c7bd', signal),
    ethCall(cfg, pool, '0x0dfe1681', signal),
    cfg.staderEvm ? ethCall(cfg, cfg.staderEvm, '0xe6aa216c', signal) : Promise.resolve(null),
  ]);
  let poolE8: bigint | null = null;
  if (slot0.ok && token0.ok) {
    const sqrt = word(slot0.data, 0);
    const p = (sqrt * sqrt * 10n ** 8n) / Q192; // token1 per token0; both tokens have 8 decimals
    const hbarxFirst = ('0x' + token0.data.slice(-40)).toLowerCase() === evmOf(cfg.hbarx).toLowerCase();
    poolE8 = hbarxFirst ? p : p > 0n ? 10n ** 16n / p : null;
  }
  return { poolE8, rateE8: rate && rate.ok ? word(rate.data, 0) : null };
}
