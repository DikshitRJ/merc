# lean-checker: the Merc Lean library pre-built, plus a small HTTP server that
# fills templates or checks LLM proof bodies. Build context: proofs/.
#   docker build -t lean-checker -f proofs/checker/Dockerfile --build-arg VCS_REF="$(git rev-parse HEAD)" proofs
#   docker run --read-only --network none -p 8090:8090 lean-checker
# The network is needed only at build time (elan and the Lean toolchain).
# Base images are pinned by digest. The elan release is pinned by version and sha256.
FROM rust:1.99-slim-bookworm@sha256:f2c004e3d2d8b547e8cf7ffbc29205385f4e71d23e53e4e383065db5e9f822cd AS server
WORKDIR /src
COPY checker/Cargo.toml checker/Cargo.lock ./
COPY checker/src ./src
RUN cargo build --release --locked --bin lean-checker

# Build stage for Lean: curl and the toolchain download live here and never reach the runtime image.
FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e AS lean
RUN apt-get update && apt-get install -y --no-install-recommends curl ca-certificates \
    && rm -rf /var/lib/apt/lists/* && useradd --create-home --uid 10001 --shell /usr/sbin/nologin lean
USER 10001:10001
WORKDIR /home/lean/proofs
COPY --chown=10001:10001 lean-toolchain lakefile.toml lake-manifest.json ./
# elan v4.5.0 for x86_64 Linux, checked against a sha256 recorded here (no installer script from master).
RUN curl -sSfL -o /tmp/elan.tar.gz https://github.com/leanprover/elan/releases/download/v4.5.0/elan-x86_64-unknown-linux-gnu.tar.gz \
    && echo "797beeb1244d07a6887942f85b32b5c03339c5a69adbb24ffa6ca747eb6bd5e4  /tmp/elan.tar.gz" | sha256sum -c - \
    && tar -xzf /tmp/elan.tar.gz -C /tmp elan-init \
    && /tmp/elan-init -y --default-toolchain none --no-modify-path \
    && rm -f /tmp/elan.tar.gz /tmp/elan-init
ENV PATH="/home/lean/.elan/bin:${PATH}"
COPY --chown=10001:10001 Merc.lean ./
COPY --chown=10001:10001 Merc ./Merc
# The toolchain moves to a fixed path, so the runtime stage needs no elan and copies it once.
RUN lake build && lean --version && mv "$(lean --print-prefix)" /home/lean/lean-toolchain

FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e AS runtime
# The commit sha is public. No secret may ever go into an ARG, ENV or LABEL.
ARG VCS_REF=unknown
LABEL org.opencontainers.image.title="merc-lean-checker" \
      org.opencontainers.image.description="Merc Lean proof checker" \
      org.opencontainers.image.source="https://github.com/DikshitRJ/merc" \
      org.opencontainers.image.revision="${VCS_REF}" \
      org.opencontainers.image.licenses="MIT"
# The runtime holds the Lean toolchain, the built library and the server. It installs no package, and
# it has no curl, git or elan.
# apt-get upgrade applies the Debian security fixes released after the pinned digest was made.
RUN apt-get update && apt-get upgrade -y --no-install-recommends \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --create-home --uid 10001 --shell /usr/sbin/nologin lean
COPY --from=lean --chown=10001:10001 /home/lean/lean-toolchain /home/lean/lean-toolchain
COPY --from=lean --chown=10001:10001 /home/lean/proofs /home/lean/proofs
COPY --chown=10001:10001 checker/templates /home/lean/proofs/checker/templates
COPY --chown=10001:10001 checker/statements /home/lean/proofs/checker/statements
COPY --from=server /src/target/release/lean-checker /usr/local/bin/lean-checker
USER 10001:10001
WORKDIR /home/lean/proofs
ENV PATH="/home/lean/lean-toolchain/bin:${PATH}" \
    MERC_PROOFS_DIR=/home/lean/proofs \
    LEAN_TIMEOUT_SECS=10 \
    LEAN_MAX_JOBS=2 \
    LEAN_CHECKER_ADDR=0.0.0.0:8090
EXPOSE 8090
# bash is already in the base image, so the check needs no extra tool.
HEALTHCHECK --interval=10s --timeout=3s --start-period=10s --retries=5 \
    CMD ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/8090 && printf 'GET /health HTTP/1.0\\r\\n\\r\\n' >&3 && head -n1 <&3 | grep -q ' 200 '"]
ENTRYPOINT ["lean-checker"]
