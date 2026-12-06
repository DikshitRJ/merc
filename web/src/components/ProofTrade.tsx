/** The first end-to-end trade on testnet: a Lean-proved buy band set on the vault. */
import { hashscan } from '../config';
import { Ext } from './Icon';

const TX = '0x0ab9c4c83f00be33141f1dda36574e2b17bd2546d655d84081f2e6fce8a6ee7d';
const CARD_TS = '1796567805.299543845';

export default function ProofTrade() {
  return (
    <section className="section proof" aria-labelledby="proof-h">
      <header className="section-head">
        <h2 id="proof-h">Testnet proof trade</h2>
        <p className="muted">The full loop once, end to end: judge, plan, Lean proof, guard, then a buy band on the vault.</p>
      </header>
      <dl className="proof-figs">
        <div><dt>Call</dt><dd className="mono">setBands</dd></div>
        <div><dt>Buy band, HBAR per HBARX</dt><dd className="num">1.23578 to 1.26100</dd></div>
        <div><dt>Size</dt><dd className="num">10.00 <span className="unit">HBAR</span></dd></div>
        <div><dt>Proof hash</dt><dd className="num" title="0x1557fbc15e738aea6192d630e8ce88fcef2f2b5f69ffbc1f912a98d2f0c2cbe8">0x1557fbc1…c2cbe8</dd></div>
        <div><dt>Time, UTC</dt><dd className="num">6 Dec, 14:37:37</dd></div>
      </dl>
      <p className="proof-links">
        <Ext href={hashscan('testnet', 'transaction', TX)}>Transaction {TX.slice(0, 10)}… on HashScan</Ext>
        <Ext href={hashscan('testnet', 'transaction', CARD_TS)}>The card it executed, on HCS</Ext>
        <Ext href={hashscan('testnet', 'contract', '0.0.11761548')}>Testnet vault 0.0.11761548</Ext>
        <Ext href={hashscan('testnet', 'topic', '0.0.11761461')}>Judgments topic 0.0.11761461</Ext>
        <Ext href={hashscan('testnet', 'topic', '0.0.11761460')}>Decisions topic 0.0.11761460</Ext>
      </p>
    </section>
  );
}
