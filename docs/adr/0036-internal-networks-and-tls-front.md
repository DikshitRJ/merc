# 0036. Internal networks and a TLS front

- Date: 2026-12-05
- Status: Accepted

## Context

- The owner requires that outside clients reach only the public API: MCP, A2A, the read API and UCP.
- Postgres was on the default network with internet access and a localhost host port.
- The API is published as plain HTTP on every interface. It will be named by an ENS name.

## Decision

- Postgres joins only the internal `db` network. Lean-checker joins only the internal `lean` network. Neither publishes a port.
- The agent joins `db`, `lean` and `egress`. It is the only service with a port, on `API_PUBLISH` (default `127.0.0.1:8080`).
- Postgres requires scram-sha-256 for every TCP login. Every `tmpfs` is noexec, nosuid and nodev.
- Host access for tests comes only from `deploy/docker-compose.test.yml`.
- TLS ends in a front proxy: a Cloudflare Tunnel, or Caddy with automatic HTTPS. ENS records point to the HTTPS URL on a DNS name.

## Consequences

- A compromised lean-checker or Postgres cannot call out to the internet.
- Host tools that need Postgres use the test override, or run inside the agent container.
- A public deployment needs a DNS name and a proxy or tunnel. `deploy_test.sh` fails if Postgres or lean-checker gets a port or a non-internal network.
