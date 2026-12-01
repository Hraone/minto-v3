FROM rust:1.91-bookworm AS builder
WORKDIR /app

COPY Cargo.toml ./
COPY backend/Cargo.toml backend/Cargo.toml
COPY backend/src backend/src

RUN cargo build --release --package minto-api

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/minto-api /usr/local/bin/minto-api

ENV HOST=0.0.0.0
ENV PORT=3000
EXPOSE 3000
USER 10001:10001
ENTRYPOINT ["/usr/local/bin/minto-api"]
