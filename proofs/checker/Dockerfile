# lean-checker: the Merc Lean library pre-built, plus a small HTTP server that
# fills templates or checks LLM proof bodies. Build context: proofs/.
FROM rust:1.99-slim-bookworm AS server
WORKDIR /src
COPY checker/Cargo.toml checker/Cargo.lock* ./
COPY checker/src ./src
RUN cargo build --release --bin lean-checker

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends curl ca-certificates git \
    && rm -rf /var/lib/apt/lists/* && useradd -r -u 10001 -m lean
USER lean
WORKDIR /home/lean/proofs
COPY --chown=lean lean-toolchain lakefile.toml ./
RUN curl -sSf https://raw.githubusercontent.com/leanprover/elan/master/elan-init.sh \
    | sh -s -- -y --default-toolchain none
ENV PATH="/home/lean/.elan/bin:${PATH}"
COPY --chown=lean Merc.lean ./
COPY --chown=lean Merc ./Merc
COPY --chown=lean checker/templates ./templates
RUN lake build
COPY --from=server /src/target/release/lean-checker /usr/local/bin/lean-checker
EXPOSE 8090
ENTRYPOINT ["lean-checker"]
