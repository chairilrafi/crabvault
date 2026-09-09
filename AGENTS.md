# AGENTS.md

Guidance for AI agents and new contributors working in this repository.

## Project in one line

Crabvault is a Rust (`axum`) HTTP storage gateway in front of an S3-compatible object store
(RustFS), giving backend apps key-authenticated object writes plus public read URLs.

## Commands

Run from the repo root or `gateway/` (Cargo workspace member):

```bash
cargo build                                 # build (workspace: gateway/)
cargo test                                  # unit + HTTP integration tests
cargo clippy --all-targets -- -D warnings   # lint (must be clean)
cargo fmt --all --check                     # format check
cargo run -p crabvault-gateway              # run locally
```

The binary reads `config/gateway.toml` (override with `CRABVAULT_CONFIG`) and `S3_*`,
`PUBLIC_BASE_URL`, `MAX_BODY_BYTES`, `RATE_LIMIT_*` env vars. See `docs.md` §3.

## Layout

- `gateway/src/lib.rs` — module root (also exported for tests).
- `gateway/src/main.rs` — binary entrypoint: config → S3 client → router → serve.
- `gateway/src/routes/` — axum handlers, one file per concern
  (`upload.rs`, `download.rs`, `list.rs`, `delete.rs`, `scope.rs`, `types.rs`, `mod.rs`).
- `gateway/src/mapper.rs` — snake_case validation + `app_allows_bucket` scope rules.
- `gateway/src/error.rs` — `ApiError` enum → RFC 7807 `Problem`.
- `gateway/src/s3.rs` — `aws-sdk-s3` wrapper.
- `gateway/src/compress.rs` — gzip + content-type heuristics.
- `gateway/src/docs.rs` — OpenAPI document + `/docs` HTML (dummy `#[utoipa::path]` fns).
- `gateway/tests/integration_http.rs` — router-level HTTP tests (no live S3 needed).
- `infra/` — docker-compose (RustFS + gateway + optional Caddy), Dockerfile.
- `docs/` — superpowers spec; `docs.md` is the human technical doc.

## Conventions / constraints

- **User-facing strings are English only** (errors, titles, descriptions, docs).
- Responses: plain JSON on success; RFC 7807 `application/problem+json` on error. No
  `{status_code, data}` envelope.
- Naming: buckets & object path segments are lowercase snake_case; the final segment may
  have an extension. Enforced in `mapper.rs` — keep tests in sync.
- Write/delete require `X-API-Key`; reads are public. Do not weaken scope checks.
- Handler extractor order matters in axum (body-consuming extractor last).
- OpenAPI lives in `gateway/src/docs.rs` with dead-code dummy handlers; handlers themselves
  deliberately avoid `#[utoipa::path]` to keep the raw-bytes body extractor working.
- Run `cargo clippy --all-targets -- -D warnings` and `cargo fmt` before committing.
- Commit messages: concise conventional-style (feat:/fix:/docs:/chore:/test:).
