# lean-checker: the Merc Lean library pre-built, plus a small HTTP server that
# fills templates or checks LLM proof bodies. Build context: proofs/.
#   docker build -t lean-checker -f proofs/checker/Dockerfile proofs
#   docker run --read-only --network none -p 8090:8090 lean-checker
# The network is needed only at build time (elan and the Lean toolchain).
FROM rust:1.99-slim-bookworm AS server
WORKDIR /src
COPY checker/Cargo.toml checker/Cargo.lock ./
COPY checker/src ./src
RUN cargo build --release --locked --bin lean-checker

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends curl ca-certificates git \
    && rm -rf /var/lib/apt/lists/* && useradd -r -u 10001 -m lean
USER lean
WORKDIR /home/lean/proofs
COPY --chown=lean lean-toolchain lakefile.toml lake-manifest.json ./
RUN curl -sSf https://raw.githubusercontent.com/leanprover/elan/master/elan-init.sh \
    | sh -s -- -y --default-toolchain none
ENV PATH="/home/lean/.elan/bin:${PATH}"
COPY --chown=lean Merc.lean ./
COPY --chown=lean Merc ./Merc
RUN lake build && lean --version
COPY --chown=lean checker/templates ./checker/templates
COPY --chown=lean checker/statements ./checker/statements
COPY --from=server /src/target/release/lean-checker /usr/local/bin/lean-checker
ENV MERC_PROOFS_DIR=/home/lean/proofs \
    LEAN_TIMEOUT_SECS=10 \
    LEAN_MAX_JOBS=2 \
    LEAN_CHECKER_ADDR=0.0.0.0:8090
EXPOSE 8090
HEALTHCHECK --interval=10s --timeout=3s --retries=5 CMD curl -fsS http://127.0.0.1:8090/health || exit 1
ENTRYPOINT ["lean-checker"]
