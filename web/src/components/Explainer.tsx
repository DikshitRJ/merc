/** Looping diagram of one Merc tick: a dump below the redemption rate to a logged exit. */
import { useEffect, useRef, useState } from 'react';

const STEPS = [
  ['Dump', 'A seller dumps HBARX on SaucerSwap below the Stader redemption rate.'],
  ['Observe', 'Merc sees the pool price fall under the rate and measures the gap.'],
  ['Investigate', 'It traces the seller: wallet history, flows and recent events.'],
  ['Judge', 'A judge labels the seller and states a confidence p.'],
  ['Gate', 'The gate trades only when p clears the break-even p*.'],
  ['Plan', 'Plan writes a buy band under the rate, with a size and a loss bound.'],
  ['Prove', 'Lean proves the plan cannot lose more than its bound.'],
  ['Guard', 'Guard checks size, inventory and daily loss limits.'],
  ['Place', 'The vault places the buy band in the SaucerSwap V2 pool.'],
  ['Exit', 'Later the vault redeems with Stader, or sells near the rate.'],
  ['Log', 'Each step lands on Hedera HCS, in order, for anyone to check.'],
] as const;

const LAST = STEPS.length - 1;
const STEP_MS = 2600;
const HOLD_MS = 4200;
const PRICE = 'M40 92 L90 96 L140 90 L190 94 L205 100 L225 196 L240 204 L280 198 L330 206 L380 200 L430 203 L480 199 L520 196 L580 160 L640 112 L700 94 L760 90';
const FILLS = [282, 334, 386, 438, 490];

export default function Explainer() {
  const reduced = typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const [step, setStep] = useState(reduced ? LAST : 0);
  const [paused, setPaused] = useState(reduced);
  const [visible, setVisible] = useState(true);
  const ref = useRef<HTMLElement>(null);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const io = new IntersectionObserver(([e]) => setVisible(e.isIntersecting), { threshold: 0.2 });
    io.observe(el);
    return () => io.disconnect();
  }, []);

  useEffect(() => {
    if (paused || !visible) return;
    const id = window.setTimeout(() => setStep((s) => (s >= LAST ? 0 : s + 1)), step === LAST ? HOLD_MS : STEP_MS);
    return () => window.clearTimeout(id);
  }, [step, paused, visible]);

  const on = (n: number) => (step >= n ? 'on' : '');
  const drawn = step === 0 ? 0.68 : step < 9 ? 0.4 : 0;

  return (
    <section ref={ref} className="explainer" aria-labelledby="explainer-h">
      <div className="explainer-text">
        <h1 id="explainer-h">An agentic market maker for Hedera’s Liquid Staking Token</h1>
        <p className="lede">
          Merc buys HBARX from forced sellers below the Stader redemption rate. Every trade is Lean-verified, and every judgment, plan and proof is public on Hedera HCS.
        </p>
      </div>
      <div className="explainer-body">
        <figure className="scene" aria-label={`Step ${step + 1} of ${STEPS.length}: ${STEPS[step][1]}`}>
          <svg viewBox="0 0 800 340" role="img" aria-hidden="true">
            <line className="grid" x1="40" x2="760" y1="250" y2="250" />
            <line className="rate" x1="40" x2="760" y1="80" y2="80" />
            <text className="t-rate" x="760" y="70" textAnchor="end">Stader redemption rate R</text>
            <text className="t-axis" x="40" y="268">SaucerSwap V2 pool price, HBAR per HBARX</text>

            <g className={'layer ' + on(8)}>
              <rect className="band-fill" x="260" y="178" width="300" height="34" />
            </g>
            <g className={'layer ' + on(5)}>
              <rect className="band-plan" x="260" y="178" width="300" height="34" />
              <text className="t-label" x="572" y="192">buy band</text>
            </g>
            <g className={'layer ' + on(6)}>
              <rect className="band-proved" x="260" y="178" width="300" height="34" />
              <text className="t-accent" x="572" y="208">proved in Lean</text>
            </g>
            <g className={'layer ' + on(7)}>
              <path className="bracket" d="M566 214 v14 h-306 v-14" />
              <text className="t-label" x="572" y="232">size within limits</text>
            </g>

            <path className="price" d={PRICE} pathLength={1} style={{ strokeDashoffset: drawn }} />

            <g className={'layer ' + on(8)}>
              {FILLS.map((x, i) => (
                <circle key={x} className="fill-mark" cx={x} cy={i % 2 ? 203 : 199} r="3.5" style={{ transitionDelay: `${i * 120}ms` }} />
              ))}
            </g>
            <g className={'layer ' + on(1)}>
              <path className="gap" d="M300 84 v108 M294 84 h12 M294 192 h12" />
              <text className="t-label" x="312" y="142">gap</text>
            </g>
            <g className={'layer ' + on(2)}>
              <circle className="seller" cx="225" cy="196" r="13" />
              <text className="t-label" x="215" y="232" textAnchor="end">seller traced</text>
            </g>
            <g className={'layer ' + on(3)}>
              <text className="t-ink" x="360" y="120">forced liquidation</text>
              <text className="t-mono" x="360" y="140">p 0.88</text>
            </g>
            <g className={'layer ' + on(4)}>
              <text className="t-mono t-accent" x="430" y="140">&gt; p* 0.62, trade</text>
            </g>
            <g className={'layer ' + on(9)}>
              <path className="exit" d="M610 150 V92 M603 100 l7 -8 l7 8" />
              <text className="t-label" x="622" y="136">redeem at R</text>
            </g>

            <line className="pipe" x1="40" x2="760" y1="300" y2="300" />
            {STEPS.map(([name], i) => {
              const x = 40 + i * 72;
              const state = i === step ? 'now' : i < step ? 'done' : '';
              return (
                <g key={name} className={'node ' + state}>
                  <rect className={'hcs ' + (step === LAST ? 'on' : '')} x={x - 3} y="282" width="6" height="6" style={{ transitionDelay: `${i * 90}ms` }} />
                  <circle cx={x} cy="300" r="5" />
                  <text x={x} y="324" textAnchor={i === 0 ? 'start' : i === LAST ? 'end' : 'middle'}>{name.toLowerCase()}</text>
                </g>
              );
            })}
          </svg>
        </figure>
        <div className="steps">
          <ol>
            {STEPS.map(([name, line], i) => (
              <li key={name} className={i === step ? 'now' : i < step ? 'done' : ''}>
                <button type="button" onClick={() => { setStep(i); setPaused(true); }} aria-current={i === step ? 'step' : undefined}>
                  <span className="n num">{String(i + 1).padStart(2, '0')}</span>
                  <span className="s-name">{name}</span>
                  <span className="s-line">{line}</span>
                </button>
              </li>
            ))}
          </ol>
          <button type="button" className="btn-quiet" onClick={() => setPaused((p) => !p)}>
            {paused ? 'Play the loop' : 'Pause the loop'}
          </button>
        </div>
      </div>
    </section>
  );
}
