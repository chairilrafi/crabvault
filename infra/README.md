# Running Crabvault with Docker Compose

This brings up the full stack for a homelab:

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
