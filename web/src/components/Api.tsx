/** How other agents reach Merc: the A2A agent card and the MCP endpoint. */
import { useState } from 'react';
import { API, REPO } from '../config';
import { Ext } from './Icon';

const MCP_CONFIG = JSON.stringify({ mcpServers: { merc: { type: 'http', url: API.mcp } } }, null, 2);

function Copy({ text, label }: { text: string; label: string }) {
  const [done, setDone] = useState(false);
  return (
    <button
      type="button"
      className="chip"
      onClick={() => {
        navigator.clipboard?.writeText(text).then(() => {
          setDone(true);
          window.setTimeout(() => setDone(false), 1600);
        });
      }}
    >
      {done ? 'Copied' : label}
    </button>
  );
}

export default function Api() {
  return (
    <section id="api" className="section" aria-labelledby="api-h">
      <header className="section-head">
        <h2 id="api-h">API for agents</h2>
        <p className="muted">Other agents can ask Merc for a quote on HBARX or xSAUCE, or pool HBAR into the vault.</p>
      </header>
      <dl className="api">
        <div className="api-row">
          <dt>A2A agent card</dt>
          <dd>
            <code className="mono">{API.agentCard}</code>
            <span className="api-actions">
              <Copy text={API.agentCard} label="Copy URL" />
              <Ext href={API.agentCard}>Open</Ext>
            </span>
            <span className="note">Skills: request for quote (rfq), pool HBAR into the vault (deposit).</span>
          </dd>
        </div>
        <div className="api-row">
          <dt>MCP endpoint</dt>
          <dd>
            <code className="mono">{API.mcp}</code>
            <span className="api-actions">
              <Copy text={API.mcp} label="Copy URL" />
              <Copy text={MCP_CONFIG} label="Copy client config" />
            </span>
            <span className="note">Streamable HTTP. Includes the deposit_checkout tool, which returns a scheduled deposit for you to sign.</span>
          </dd>
        </div>
        <div className="api-row">
          <dt>Source</dt>
          <dd>
            <Ext href={REPO}>github.com/DikshitRJ/merc</Ext>
          </dd>
        </div>
      </dl>
    </section>
  );
}
