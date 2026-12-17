FROM rust:1.99-bookworm AS builder
RUN apt-get update \
    && apt-get install -y --no-install-recommends cmake pkg-config libssl-dev \
    && rm -rf /var/lib/apt/lists/*
RUN rustup target add wasm32-unknown-unknown \
    && cargo install dioxus-cli --version 0.7.10 --locked
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,target=/src/target,sharing=locked \
    dx bundle --release --platform web --package ideapot-server --out-dir /app/dist \
    && cargo build --release -p ideapot-server --features otel \
    && cargo build --release -p ideapot-daemon -p ideapot-cli \
    && mkdir -p /out \
    && cp target/release/ideapot-server target/release/ideapot-daemon target/release/ideapot-cli /out/

FROM builder AS test-kit-builder
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,target=/src/target-test-kit,sharing=locked \
    CARGO_TARGET_DIR=/src/target-test-kit cargo build --release -p ideapot-server --features "test-kit" \
    && mkdir -p /out-test-kit \
    && cp /src/target-test-kit/release/ideapot-server /src/target-test-kit/release/ideapot-connector-fake /out-test-kit/

FROM debian:bookworm-slim AS test-kit-runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libssl3 \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=test-kit-builder /out-test-kit/ideapot-server /app/server
COPY --from=test-kit-builder /out-test-kit/ideapot-connector-fake /app/connector-fake
COPY --from=builder /out/ideapot-cli /app/cli
COPY --from=builder /app/dist/public /app/public
ENV IP=0.0.0.0 PORT=8080
EXPOSE 8080
CMD ["/app/server"]

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libssl3 \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /out/ideapot-server /app/server
COPY --from=builder /out/ideapot-daemon /app/daemon
COPY --from=builder /out/ideapot-cli /app/cli
COPY --from=builder /app/dist/public /app/public
ENV IP=0.0.0.0 PORT=8080
EXPOSE 8080
CMD ["/app/server"]
FROM mcr.microsoft.com/playwright:v1.64.1-noble AS playwright-pilot
RUN apt-get update \
    && apt-get install -y --no-install-recommends libnss3-tools postgresql-client \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /e2e
COPY --from=builder /out/ideapot-cli /app/cli
ENV IDEAPOT_CLI=/app/cli

FROM mcr.microsoft.com/playwright:v1.64.1-noble AS playwright
# `psql` makes, changes and drops the scratch PostgreSQL ledger of deletion-audit-flow.spec.ts.
RUN apt-get update \
    && apt-get install -y --no-install-recommends postgresql-client \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /e2e
COPY --from=builder /out/ideapot-cli /app/cli
ENV IDEAPOT_CLI=/app/cli
