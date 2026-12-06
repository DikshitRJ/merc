/** Per-network ids for the Merc dashboard. Empty strings mean "not deployed yet". */
export type Net = 'mainnet' | 'testnet';

export type TopicKey = 'decisions' | 'judgments' | 'ledger' | 'playbook' | 'ops';

export interface NetConfig {
  mirror: string;
  agent: string;
  guardian: string;
  vault: string;
  vaultEvm: string;
  shareToken: string;
  topics: Record<TopicKey, string>;
  hbarx: string;
  stader: string;
  staderEvm: string;
  pool: string;
}

/** Long-zero EVM address of a Hedera entity id. */
export const evmOf = (id: string): string =>
  id ? '0x' + BigInt(id.split('.')[2]).toString(16).padStart(40, '0') : '';

export const CONFIG: Record<Net, NetConfig> = {
  mainnet: {
    mirror: 'https://mainnet.mirrornode.hedera.com/api/v1',
    agent: '0.0.10979529',
    guardian: '0.0.10979528',
    vault: '0.0.10979625',
    vaultEvm: '0x536bbd00dccec2232f9a01c996e5f04eb63a3879',
    shareToken: '0.0.10979626',
    topics: {
      decisions: '0.0.10979615',
      judgments: '0.0.10979616',
      ledger: '0.0.10979617',
      playbook: '0.0.10979618',
      ops: '0.0.10979619',
    },
    hbarx: '0.0.834116',
    stader: '0.0.1412503',
    staderEvm: evmOf('0.0.1412503'),
    pool: '0.0.3961531',
  },
  testnet: {
    mirror: 'https://testnet.mirrornode.hedera.com/api/v1',
    agent: '0.0.11759599',
    guardian: '0.0.11760040',
    vault: '0.0.11761548',
    vaultEvm: '0x700de116fce3e6244e314383c5762f30d21483dd',
    shareToken: '',
    topics: {
      decisions: '0.0.11761460',
      judgments: '0.0.11761461',
      ledger: '0.0.11761462',
      playbook: '0.0.11761463',
      ops: '0.0.11761464',
    },
    hbarx: '0.0.11761379',
    // TestnetStader mock from contracts/broadcast/TestnetSetup.s.sol/296.
    stader: '',
    staderEvm: '0xd928198a6d1ad4b53c1e3170407943bdb08f1f52',
    pool: '0.0.11761416',
  },
};

export const TOPIC_ORDER: TopicKey[] = ['decisions', 'judgments', 'ledger', 'playbook', 'ops'];

export const POLL_MS = 30_000;

export const REPO = 'https://github.com/DikshitRJ/merc';
export const SHOWCASE = 'https://ethglobal.com/showcase/merc-e60a6';
export const API = {
  agentCard: 'https://merc-api.dikshitrj.in/.well-known/agent-card.json',
  mcp: 'https://merc-api.dikshitrj.in/mcp',
};

export const hashscan = (net: Net, kind: 'account' | 'contract' | 'topic' | 'token' | 'transaction', id: string) =>
  `https://hashscan.io/${net}/${kind}/${id}`;
