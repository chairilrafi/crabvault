# Crabvault — technical documentation

This is the in-depth companion to the [README](README.md). It describes the architecture,
configuration, request/response contracts, and the reasoning behind the design.

## 1. What Crabvault is

Crabvault is a thin HTTP **storage gateway** that sits in front of an S3-compatible object
store (RustFS by default). It gives many backend applications one uniform HTTP API to store
and fetch objects. The gateway owns authentication (per-app API keys), path scope
enforcement, optional at-rest compression, and serves a stable public read URL.

### Why a gateway at all?

- Backends stay focused on business logic; they don't need S3 SDK credentials or bucket
  management.
- One place to enforce naming, scoping, rate limits, and (in the future) other policy.
- A single public URL scheme (`/files/{app}/{bucket}/{path}`) that the frontend can use
  directly for reads.

## 2. Architecture

```
Backend apps (Go) ──HTTPS────▶  Crabvault gateway ──S3 API──▶  RustFS store
                                      │
Frontend ──HTTPS────▶ /files/{app}/{bucket}/{path}  (public read)
```

The gateway is a Rust binary built with:

- `axum` — HTTP server and routing.
- `aws-sdk-s3` — S3 client used to talk to RustFS.
- `flate2` — gzip compression.
- `tower-http` — request body limit.
- `utoipa` — OpenAPI document generation.

A reverse proxy (Caddy) terminates TLS in front of the gateway for production/public use.

### Module map (`gateway/src`)

| Module            | Responsibility                                        |
| ----------------- | ----------------------------------------------------- |
| `router`          | Endpoint wiring + the HTTP server wiring in `main.rs` |
| `routes/upload`   | `POST /v1/buckets/{bucket}/objects/{path}`            |
| `routes/download` | Public read endpoints (both URL shapes)               |
| `routes/list`     | `GET /v1/buckets/{bucket}`                            |
| `routes/delete`   | `DELETE /v1/buckets/{bucket}/objects/{path}`          |
| `auth`            | `X-API-Key` header → `AuthenticatedApp`               |
| `mapper`          | snake_case validation + app→bucket scope              |
| `s3`              | Thin wrapper over the S3 client                       |
| `compress`        | gzip helpers + content-type heuristics                |
| `rate_limit`      | Fixed-window limiter                                  |
| `error`           | `ApiError` + RFC 7807 `Problem` document              |
| `config`          | `gateway.toml` parsing + app registry                 |
| `docs`            | OpenAPI document + human docs page                    |

## 3. Configuration

### `gateway.toml`

```toml
bind_addr = "0.0.0.0:8080"      # address the gateway binds
key_prefix = "crabvault"        # optional prefix in front of every stored key

[[apps]]
name = "accounts"               # app identity (appears in public URLs)
api_key = "replace-me"          # secret sent in the X-API-Key header
allowed_buckets = ["avatars", "documents/*"]
```

- `name` must be a valid snake_case segment.
- `allowed_buckets`: literal bucket names or a prefix with a trailing `*`. Empty list = the
  app may access all buckets.
- Load via `CRABVAULT_CONFIG` (default `config/gateway.toml`).

### Environment

| Variable                          | Default                     | Purpose                                    |
| --------------------------------- | --------------------------- | ------------------------------------------ |
| `S3_ENDPOINT`                     | `http://localhost:9000`     | RustFS / S3 endpoint                       |
| `S3_REGION`                       | `us-east-1`                 | Region for signing                         |
| `S3_ACCESS_KEY` / `S3_SECRET_KEY` | `minioadmin` / `minioadmin` | Credentials for the S3 client              |
| `PUBLIC_BASE_URL`                 | `http://<bind_addr>`        | Base used to build public read URLs        |
| `MAX_BODY_BYTES`                  | `10485760` (10 MiB)         | Max upload size                            |
| `RATE_LIMIT_REQUESTS_PER_MINUTE`  | `600`                       | Fixed-window limiter capacity              |
| `RATE_LIMIT_BURST`                | `20`                        | Burst allowance (currently informational)  |
| `CRABVAULT_CONFIG`                | `config/gateway.toml`       | Path to the TOML config                    |
| `RUST_LOG`                        | `info`                      | tracing filter                             |

## 4. API & data model

A **bucket** is a logical container name (snake_case, ≤64 chars, starts with a letter) that
maps directly to a real S3 bucket. An **object** lives under `{bucket}/{path}` where `path`
may contain nested snake_case segments and an optional trailing file extension. Every stored
object is physically addressed inside `{bucket}` as `{key_prefix}/{path}` (or `{path}` when
`key_prefix` is empty).

### Conventions

- Bucket: `^[a-z][a-z0-9_]{0,63}$`
- Segment: `^[a-z][a-z0-9_]*`
- Final segment may carry an extension: `^.+\.[A-Za-z0-9]+$`

### Endpoints

#### POST `/v1/buckets/{bucket}/objects/{path}`

Upload raw bytes. Query `?compress=1` (also `true`/`yes`/`on`) to gzip at rest.

- Auth: `X-API-Key` (the app must own `{bucket}`)
- Body: raw bytes (use `Content-Type` for the app's file type)
- Success `201`:

```json
{
  "url": "https://…/files/accounts/avatars/user_1.png",
  "size": 41201,
  "contentType": "image/png",
  "etag": "…",
  "compressed": true
}
```

#### GET `/v1/buckets/{bucket}/objects/{path}`

Public download of the object. Returns the raw bytes with a content type inferred from the
extension and correct headers. Transparently decompresses objects stored gzipped.

#### GET `/v1/buckets/{bucket}?prefix=…`

Public list. Returns object keys under the bucket (optionally filtered by `prefix`).

```json
{ "bucket": "avatars", "keys": ["user_1.png"], "truncated": false }
```

#### DELETE `/v1/buckets/{bucket}/objects/{path}`

Auth: `X-API-Key` (same scope check as upload). Returns `204` on success.

#### GET `/files/{app}/{bucket}/{path}`

Public read URL — the canonical shape returned for fetched content. The `{app}` segment is
validated (snake_case) and must match the app that owns the bucket for the URL to resolve
to data.

### Errors

Success responses carry plain JSON (no envelope). Errors are RFC 7807
`application/problem+json`:

```json
{
  "type": "/errors/not-found",
  "title": "Not Found",
  "status": 404,
  "detail": "object or bucket not found: avatars/missing.png",
  "instance": "/v1/buckets/avatars/objects/missing.png"
}
```

| Status | Meaning                                      |
| ------ | -------------------------------------------- |
| 400    | Invalid bucket/path/prefix (validation)      |
| 401    | Missing or unknown `X-API-Key`               |
| 403    | Bucket outside the app's scope               |
| 404    | Object / bucket not found                    |
| 413    | Request body exceeded `MAX_BODY_BYTES`       |
| 429    | Rate limit exceeded (`Retry-After` in seconds) |
| 500    | Internal / backend S3 error                  |

### Security model

- **Reads are public and permanent.** Anyone with the URL can fetch the object. URLs are
  app-scoped by construction, but there is no expiry. This is intentional for v1 (see
  non-goals) and is suited to a homelab / LAN.
- **Writes and deletes are authenticated.** `X-API-Key` must match a configured app, and
  the app must be allowed the target bucket (`app_allows_bucket`).
- Path traversal is neutralized by HTTP path normalization (`..` never routes) and the
  snake_case validator rejects `..`, uppercase, or invalid characters on the write path.
- TLS should be terminated by the reverse proxy; this is assumed for any network beyond
  localhost.

## 5. Compression

Uploads may request compression via `?compress=1`. Stored objects are gzip-encoded. On
download:

- If the stored bytes carry the gzip magic header, the gateway decompresses and serves the
  plain content (setting `Content-Encoding: identity`).
- Otherwise it serves the bytes as-is.

Binary formats (png/jpeg/mp4) are already compressed; the `is_compressible` helper marks
text-like types as best candidates. For homelab use you may still pass `?compress=1` for
any type.

## 6. Development

```
cd gateway
cargo build
cargo run                  # local dev with config/gateway.toml + S3_* env
cargo test                 # unit + HTTP integration tests
cargo clippy --all-targets -- -D warnings
cargo fmt --all --check
```

Integration tests exercise the router without a live backend store: only requests that
fail *before* reaching S3 (auth, validation, scope) are covered. The happy path against a
real RustFS is validated via the docker-compose smoke test.

## 7. Roadmap / non-goals

Planned or deferred, not implemented in v1:

- Server-side encryption at rest is not implemented; only TLS is assumed.
- No JWT / per-user authorization or user management.
- No expiring signed URLs (all reads permanent).
- No multipart/chunked streaming for very large objects.
- No bucket lifecycle, notifications, replication, or bucket provisioning from the gateway.

## 8. Repository layout

```
crabvault/
├── Cargo.toml              # workspace root
├── README.md               # overview + quickstart + diagram
├── docs.md                 # this document
├── AGENTS.md               # agent-oriented guidance
├── LICENSE                 # MIT
├── gateway/                # Rust crate (the actual gateway)
│   ├── Cargo.toml
│   ├── config/gateway.example.toml
│   ├── src/{lib.rs, main.rs, error.rs, auth.rs, mapper.rs, s3.rs,
│   │        compress.rs, rate_limit.rs, config.rs, state.rs, docs.rs,
│   │        routes/{mod,upload,download,list,delete,scope,types}.rs}
│   └── tests/integration_http.rs
├── docs/
│   └── superpowers/specs/2026-09-09-crabvault-design.md
└── infra/
    ├── docker-compose.yml
    ├── Dockerfile
    ├── .env.example
    ├── config/gateway.toml
    ├── caddy/Caddyfile
    └── README.md
```