# 🦀 Crabvault

An open-source, self-hosted **storage gateway** in front of an S3-compatible object store.
Backend applications (Go, Rust, etc.) upload, read, list, and delete objects through one
HTTP API without each touching the object store directly.

Built in Rust with `axum`. Designed for the homelab: lightweight, one `docker compose up`,
and a pleasant codebase to learn Rust from.

## Architecture

```mermaid
flowchart LR
    A[Backend Apps<br/>Go services, one X-API-Key each] -->|HTTPS · X-API-Key · ?compress=1| B(Crabvault Gateway<br/>Rust / axum)
    B -->|S3 API · PUT/GET/DELETE/LIST| C[RustFS Object Store]
    D[Frontend / Browser] -->|GET public URL| B
    B --> E[OpenAPI spec<br/>/openapi.json + /docs]
```

## Highlights

- **Public, permanent, app-scoped read URLs** — `/files/{app}/{bucket}/{path}`.
  Upload returns a ready-to-use URL; the frontend fetches it directly.
- **Per-app API keys** — write/delete require `X-API-Key`; each app is scoped to its
  allowed buckets.
- **Optional per-request compression** — `?compress=1` gzips the object at rest.
- **Clean errors** — RFC 7807 `application/problem+json`, plain JSON on success
  (no envelope).
- **Self-host friendly** — `docker compose up` starts RustFS + gateway (+ optional Caddy TLS).
- **OpenAPI** — machine-readable spec at `/openapi.json`, human page at `/docs`.

## API overview

| Method | Endpoint                                             | Auth      | Body         |
| ------ | ---------------------------------------------------- | --------- | ------------ |
| POST   | `/v1/buckets/{bucket}/objects/{path}?compress=1`     | X-API-Key | raw bytes    |
| GET    | `/v1/buckets/{bucket}/objects/{path}`                | public    | —            |
| GET    | `/v1/buckets/{bucket}?prefix=`                       | public    | —            |
| DELETE | `/v1/buckets/{bucket}/objects/{path}`                | X-API-Key | —            |
| GET    | `/files/{app}/{bucket}/{path}`                       | public    | —            |
| GET    | `/openapi.json` · `/docs`                            | public    | —            |

Naming: buckets and path segments are lowercase `snake_case`; object paths may be nested
(`avatars/user_1/profile_photo.png`).

### Example (upload an avatar)

```bash
curl -X POST 'http://localhost:8080/v1/buckets/avatars/objects/user_1.png?compress=1' \
  -H 'x-api-key: <accounts-api-key>' \
  -H 'content-type: image/png' \
  --data-binary @avatar.png
```

```json
{
  "url": "http://localhost:8080/files/accounts/avatars/user_1.png",
  "size": 41201,
  "contentType": "image/png",
  "etag": "…",
  "compressed": true
}
```

Backend persists `url`; the frontend just renders `<img src="…/user_1.png">`.

## Quick start

```bash
cp infra/.env.example infra/.env                      # RustFS credentials
cp infra/config/gateway.example.toml infra/config/gateway.toml   # per-app API keys
cd infra && docker compose up -d
```

Create buckets (RustFS console at http://localhost:9001 or `mc mb`), then hit the API.
Full runbook in [infra/README.md](infra/README.md).

### Local development

```bash
cd gateway
cargo build
cargo run            # reads config/gateway.toml + S3_* env vars
```

## Documentation

- [docs.md](docs.md) — architecture, config, error format, details.
- [infra/README.md](infra/README.md) — docker-compose runbook.
- OpenAPI live spec — `/openapi.json`.

## Non-goals (v1)

No server-side/at-rest payload encryption beyond TLS, no JWT/user logins, no expiring
signed URLs (reads are permanent), no multipart streaming for very large files, no bucket
provisioning (buckets are created out-of-band).

## License

MIT — see [LICENSE](LICENSE).
