# Running Crabvault with Docker Compose

There are two compose files:

- **`docker-compose.yml`** — full local/all-in-one stack: RustFS + gateway + Caddy.
  Use this to try Crabvault from scratch.
- **`docker-compose.deploy.yml`** — deploy only the gateway as a prebuilt GHCR image
  against an existing RustFS/Caddy. This is the homelab production path; see
  [DEPLOY.md](DEPLOY.md).

This page covers the all-in-one stack for a homelab:

| Service   | Image                     | Purpose                                    | Port        |
| --------- | ------------------------- | ------------------------------------------ | ----------- |
| `rustfs`  | `rustfs/rustfs:latest`    | S3-compatible object store                 | 9000 / 9001 |
| `gateway` | built from `Dockerfile`   | Crabvault Rust gateway                     | 8080        |
| `caddy`   | `caddy:2-alpine`          | Optional TLS front                         | 80 / 443    |

## Quick start

```bash
cd infra
cp .env.example .env        # set RUSTFS_* secrets
cp config/gateway.example.toml config/gateway.toml  # set per-app API keys
docker compose up -d
```

Create buckets (one per logical bucket used by your apps) with the RustFS console at
http://localhost:9001 (`rustfsadmin` / `rustfsadmin`) or with an S3 client:

```bash
mc alias set rustfs http://localhost:9000 "$RUSTFS_ACCESS_KEY" "$RUSTFS_SECRET_KEY"
mc mb rustfs/avatars rustfs/documents rustfs/attachments
```

Smoke test:

```bash
# health + docs
curl http://localhost:8080/openapi.json

# upload an avatar (replace the API key with one from config/gateway.toml)
curl -X POST 'http://localhost:8080/v1/buckets/avatars/objects/user_1.png?compress=1' \
  -H 'x-api-key: <accounts-api-key>' -H 'content-type: image/png' \
  --data-binary @avatar.png

# public download via the URL returned by upload
curl -I 'http://localhost:8080/files/accounts/avatars/user_1.png'
```

## TLS via Caddy (optional)

Point `PUBLIC_HOST` at a domain that resolves to this machine, set
`PUBLIC_BASE_URL=https://<PUBLIC_HOST>`, then:

```bash
docker compose --profile tls up -d
```

Caddy obtains a Let's Encrypt certificate automatically.

## Notes

- RustFS runs as non-root UID `10001`. Named volumes are used so no host `chown` is needed.
- `RUSTFS_UNSAFE_BYPASS_DISK_CHECK=false` is the default; flip it to `true` only for
  throwaway single-disk testing.
- Buckets must exist before uploads. Crabvault does not create them (see non-goals).
- If host ports `9000/9001` are taken (e.g. a MinIO container), remap RustFS's published
  ports by editing the `ports:` list under `rustfs` in `docker-compose.yml`.

## Deploying against an existing RustFS (homelab production)

See [DEPLOY.md](DEPLOY.md) for the CI/CD walkthrough (GitHub Actions + self-hosted
runner, image from GHCR, `docker-compose.deploy.yml`).

## Live smoke test

The gateway has a live S3 smoke test that needs a running store (skipped otherwise):

```bash
docker run -d --name cv-smoke-rustfs -p 9010:9000 -p 9011:9001 \
  -e RUSTFS_VOLUMES=/data/rustfs0 \
  -e RUSTFS_ACCESS_KEY=crabroot -e RUSTFS_SECRET_KEY=crabsecret123 \
  -e RUSTFS_UNSAFE_BYPASS_DISK_CHECK=true -v cv_smoke_data:/data \
  rustfs/rustfs:latest

CV_SMOKE_S3_ENDPOINT=http://localhost:9010 \
S3_ACCESS_KEY=crabroot S3_SECRET_KEY=crabsecret123 \
cargo test --test live_s3
```
