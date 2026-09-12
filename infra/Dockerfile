# Multi-stage build for the crabvault gateway.
#
# Build context must be the repository root so the Cargo workspace (root
# Cargo.toml + Cargo.lock + gateway/) is available:
#
#   docker build -f infra/Dockerfile -t crabvault .

FROM rust:1.98-bookworm AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY gateway/ gateway/
RUN cargo build --release --bin crabvault

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home crabvault
COPY --from=build /build/target/release/crabvault /usr/local/bin/crabvault
USER 10001
EXPOSE 8080
ENTRYPOINT ["crabvault"]
