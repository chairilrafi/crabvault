# Multi-stage build for the crabvault gateway.
FROM rust:1.98-bookworm AS build
WORKDIR /build
COPY gateway/ .
RUN cargo build --release --bin crabvault

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /build/target/release/crabvault /usr/local/bin/crabvault
EXPOSE 8080
ENTRYPOINT ["crabvault"]