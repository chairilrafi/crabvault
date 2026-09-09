# Crabvault — Storage Gateway Design

Date: 2026-09-09
Status: Approved

## Summary

Crabvault is an open-source, self-hosted **storage gateway** written in Rust. It fronts an
S3-compatible object store (RustFS) and exposes a clean HTTP API so that many backend
applications (e.g. Go services) can upload, read, list, and delete objects without each
touching the object store directly.

It is designed for homelab use: lightweight, simple to operate, and a pleasant codebase
to learn Rust from.

## Goals / Non-Goals

### Goals
- Provide a single HTTP gateway in front of a self-hosted, S3-compatible object store.
- Per-application authentication via static API keys (`X-API-Key` header) mapped to an app identity.
- Per-app bucket/path scoping so one app cannot touch another app's data.
- Public, permanent, app-scoped read URLs for the frontend (`/files/{app}/{bucket}/{path}`).
- Optional per-request compression on upload (intended for compressible files such as images).
- OpenAPI spec served by the gateway so any project can point Scalar/Swagger at it.
- Easy self-host: single `docker compose up` (RustFS + gateway + Caddy reverse proxy for TLS).
- Open-source friendly: MIT license, config via TOML + env, `.env.example`, no secrets committed.
- All user-facing text (errors, success, info) is in English.

### Non-Goals (v1)
- Encryption at rest or app-level payload encryption.
- JWT / login flows / per-user authz.
- Signed URLs or expiring tokens (all public reads are permanent).
- Multipart or chunked/streaming uploads for very large files.
- Object lifecycle rules, notifications/webhooks, or bucket provisioning UI.
- Multi-region or distributed gateway.

## Architecture

```
Backend Apps (Go, each with its own X-API-Key)
        │  HTTPS + X-API-Key (+ optional ?compress=1 on upload)
        ▼
┌────────────────────────────── CRABVAULT (Rust/axum) ──────────────────────────────┐
│  Auth (verify key → app) ─▶ Router ─▶ Path Mapper (snake_case + app scope)        │
│                                        │                                           │
│                                        ▼                                           │
│                                S3 client (aws-sdk-s3)                              │
└───────────────────────────────────────┬───────────────────────────────────────────┘
                                        │  S3 API (HTTP)
                                        ▼
                              ┌───────────────────────┐
                              │  RUSTFS (object store) │
                              └───────────────────────┘
```

Data path: a reverse proxy (Caddy) terminates TLS in front of the gateway. Reads are
served publicly by path; writes/deletes require the per-app API key.

## API

Base path convention: buckets and path segments are **snake_case**, lowercase.
Bucket regex: `^[a-z][a-z0-9_]{1,63}$`. Object path segments each match the same rule and may be nested.

Responses are plain data with proper HTTP status codes (no envelope). Errors use
RFC 7807 `application/problem+json`.

### Endpoints

| Method | Endpoint | Auth | Body |
|---|---|---|---|
| POST | `/v1/buckets/{bucket}/objects/{path}?compress=1` | X-API-Key | raw bytes |
| GET | `/v1/buckets/{bucket}/objects/{path}` | public | — |
| GET | `/v1/buckets/{bucket}?prefix=` | public | — |
| DELETE | `/v1/buckets/{bucket}/objects/{path}` | X-API-Key | — |
| GET | `/files/{app}/{bucket}/{path}` | public | — |
| GET | `/openapi.json` (and `/docs`) | public | — |

- `{path}` may be nested: `avatars/user_1/profile_photo.png`.
- Upload response: `{ "url", "size", "content_type", "etag", "compressed" }`.
- Download is a passthrough of the object bytes with content headers.
- List returns keys under a bucket, optionally filtered by `prefix`.

### Authz model

- Read and list: public and permanent. URLs are app-scoped by construction.
- Upload and delete: require `X-API-Key`. The gateway maps the key to an app and only
  permits operations whose bucket/prefix is within that app's scope.
- Requested app for `/files/{app}/...` must match the app owning the bucket, so path cannot be forged to another app's data.

### Example upload flow (avatar)

1. FE posts the avatar to the backend (Go).
2. Backend streams raw bytes to `POST /v1/buckets/avatars/objects/user_1.png` with `X-API-Key`.
3. Gateway verifies key, validates scope, optionally compresses, stores to RustFS, returns
   `{ "url": "https://files.example.com/users/avatars/user_1.png", ... }`.
4. Backend persists the URL.
5. FE renders `<img src="https://files.example.com/users/avatars/user_1.png">` — hits the gateway directly.

## Configuration

- `gateway.toml` defines apps and their scopes/keys (git-ignored; `gateway.example.toml` committed).
- Environment overrides for endpoint URL, region, rate limits, bind address, etc. `.env.example` committed.
- No secrets are committed.

## Repository layout (monorepo)

```
crabvault/
├── README.md                  # summary + mermaid flow + quickstart
├── AGENTS.md                  # pointer for agents: structure + commands
├── docs.md                    # full guide: architecture, API, config
├── docs/
│   ├── superpowers/specs/2026-09-09-crabvault-design.md
│   └── openapi.yaml
├── assets/                    # diagrams
├── gateway/                   # Rust crate (axum)
│   ├── Cargo.toml
│   ├── config/                # config module (TOML + env)
│   ├── src/
│   │   ├── main.rs
│   │   ├── config.rs
│   │   ├── state.rs
│   │   ├── auth.rs
│   │   ├── mapper.rs
│   │   ├── s3.rs
│   │   ├── compress.rs
│   │   ├── rate_limit.rs
│   │   ├── error.rs           # RFC7807
│   │   ├── openapi.rs
│   │   └── routes/            # upload/download/list/delete/mod
│   └── tests/
└── infra/
    ├── docker-compose.yml     # RustFS + gateway + Caddy
    ├── rustfs/
    ├── caddy/Caddyfile
    └── README.md
```

## Security

- TLS termination at the reverse proxy.
- Per-app static API keys stored in config.
- Strict scope validation on every write/delete.
- Rate limiting per IP and per API key.

## Testing strategy

- Rust unit tests for auth, mapper (validation + scope), compress.
- Integration tests against the axum router with a mock/in-memory S3 layer.
- `cargo test`, `cargo clippy`, `cargo fmt` in CI.
- Manual smoke test against real RustFS via docker-compose.

## Deliverables / Definition of done

- Rust gateway crate compiling and passing tests/clippy/fmt.
- docker-compose bringing up RustFS + gateway + Caddy.
- OpenAPI served at `/openapi.json` with UI at `/docs`.
- README + docs.md + AGENTS.md committed.
- MIT LICENSE file.
