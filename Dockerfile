FROM rust:1.96-bookworm AS builder
RUN apt-get update \
    && apt-get install -y --no-install-recommends cmake pkg-config libssl-dev \
    && rm -rf /var/lib/apt/lists/*
RUN rustup target add wasm32-unknown-unknown \
    && cargo install dioxus-cli --version 0.7.10 --locked
WORKDIR /src
COPY . .
RUN dx bundle --platform web --package ideapot-server --out-dir /app/dist \
    && cargo build --release -p ideapot-server -p ideapot-daemon -p ideapot-cli

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libssl3 \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /src/target/release/ideapot-server /app/server
COPY --from=builder /src/target/release/ideapot-daemon /app/daemon
COPY --from=builder /src/target/release/ideapot-cli /app/cli
COPY --from=builder /app/dist/public /app/public
ENV IP=0.0.0.0 PORT=8080
EXPOSE 8080
CMD ["/app/server"]
