# Deploying crabvault to a homelab (RustFS + Caddy already present)

This guide assumes the homelab already runs **RustFS** (S3 on `:9000`, console on
`:9001`) and **Caddy**, and that you only want to deploy the **gateway** as a
prebuilt image. Deployment is driven by GitHub Actions and executed by a
**self-hosted runner running on the homelab**.

```
GitHub push to main
      │
      ▼
[verify]  fmt + clippy + test
      │
      ▼
[build]   docker buildx → ghcr.io/chairilrafi11/crabvault:latest (+ :sha-xxxx)
      │
      ▼
[deploy]  self-hosted runner on homelab:
          git reset --hard origin/main
          docker compose -f docker-compose.deploy.yml --env-file deploy.env pull
          docker compose -f docker-compose.deploy.yml --env-file deploy.env up -d
          curl /health
```

## One-time setup on the homelab

### 1. Register a self-hosted runner

In GitHub: **Settings → Actions → Runners → New self-hosted runner** (Linux x64).
Follow the shown commands, and give it the extra label `homelab`:

```bash
./config.sh --url https://github.com/chairilrafi11/crabvault --token <TOKEN> \
  --labels homelab --unattended
sudo ./svc.sh install && sudo ./svc.sh start
```

The runner needs `docker` and `docker compose` available to its user, and `curl`.

### 2. Set the repository variable

**Settings → Secrets and variables → Actions → Variables → New variable**

| Name                    | Value                                    |
| ----------------------- | ---------------------------------------- |
| `CRABVAULT_DEPLOY_PATH` | e.g. `/home/chairil/crabvault`           |

### 3. Clone the repo to that path

```bash
git clone git@github.com:chairilrafi11/crabvault.git /home/chairil/crabvault
```

The deploy job will `git reset --hard origin/main` here on each deploy. Your
git-ignored files (`infra/deploy.env`, `infra/config/gateway.toml`) are preserved.

### 4. Create the local secrets/config (not committed)

```bash
cd /home/chairil/crabvault/infra
cp deploy.env.example deploy.env
cp config/gateway.example.toml config/gateway.toml
```

Edit `deploy.env`:

```env
CRABVAULT_IMAGE=ghcr.io/chairilrafi11/crabvault:latest
S3_ENDPOINT=http://rustfs:9000          # or http://<host-ip>:9000
S3_ACCESS_KEY=<rustfs access key>
S3_SECRET_KEY=<rustfs secret key>
PUBLIC_BASE_URL=https://assets.chairil.net
CRABVAULT_CONFIG_PATH=./config/gateway.toml
GATEWAY_BIND=127.0.0.1:9002
```

Edit `config/gateway.toml` with your apps and API keys.

> **RustFS reachability:** if RustFS runs in a different compose project, put the
> gateway on that project's network (`CRABVAULT_NETWORK_EXTERNAL=true`,
> `CRABVAULT_NETWORK=<net>`) and set `S3_ENDPOINT=http://<rustfs-service>:9000`.

### 5. Expose via Caddy

Append the blocks from [`caddy/Caddyfile.homelab`](caddy/Caddyfile.homelab) to your
Caddyfile and reload Caddy. It routes both `assets.chairil.net` (public reads) and
`crabvault.chairil.net` (API) to the gateway.

### 6. First deploy

Either push to `main`, or run the workflow manually (**Actions → ci-cd → Run
workflow**). To bootstrap by hand once:

```bash
cd /home/chairil/crabvault/infra
docker compose -f docker-compose.deploy.yml --env-file deploy.env up -d
```

## Create buckets

Buckets must exist in RustFS before uploads (the gateway does not create them):

```bash
mc alias set rustfs http://<host>:9000 "$S3_ACCESS_KEY" "$S3_SECRET_KEY"
mc mb rustfs/avatars rustfs/documents rustfs/attachments
```

## Verifying a deploy

```bash
curl -fsS https://crabvault.chairil.net/health
curl -fsS https://crabvault.chairil.net/openapi.json | head
# a read URL looks like:
#   https://assets.chairil.net/files/<app>/<bucket>/<path>
```

## Rollback

Every build is also tagged with its git SHA (`:<short-sha>`). Point
`CRABVAULT_IMAGE` at that tag in `deploy.env` and re-run the deploy commands, or
`git revert` the offending commit and let CI redeploy.

## Security notes

- The gateway binds to `127.0.0.1:9002` by default (next to RustFS's 9000/9001);
  only the host's Caddy is exposed. Do not publish it beyond the reverse proxy.
- Keep `deploy.env` and `config/gateway.toml` out of git (already ignored).
- Reads are public and permanent by design (v1); writes/deletes require `X-API-Key`.
