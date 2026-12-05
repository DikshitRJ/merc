# 0038. Cloudflare Tunnel as the only entry

- Date: 2026-12-05
- Status: Accepted

## Context

- ADR 0036 put TLS in a front proxy and left the choice open.
- The owner wants TLS and no open port on the host.

## Decision

- A `tunnel` service runs `cloudflared` (pinned by digest, profile `tunnel`). It keeps an outbound connection to Cloudflare, which ends TLS on the public hostname and forwards to `http://agent:8080`.
- The main compose file publishes no port. `deploy/docker-compose.local.yml` publishes the agent on `127.0.0.1:8080` for local use.
- The tunnel and the agent share the `edge` network. The tunnel joins no other network.
- The token lives in `deploy/.env.tunnel`. Only the tunnel container loads it.
- The tunnel runs read-only, with no capabilities, `no-new-privileges` and a `cloudflared tunnel ready` health check.

## Consequences

- The host needs no inbound firewall rule. Cloudflare sees the plain HTTP between its edge and the agent after TLS ends.
- A leaked token lets someone run a connector for the tunnel. Rotate it in Cloudflare if that happens.
- The ENS records point to the HTTPS hostname, because a `.eth` name gets no CA certificate.
