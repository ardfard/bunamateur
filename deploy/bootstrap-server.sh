#!/usr/bin/env bash
# One-time (idempotent) provisioning of the dalang VM for BunAmateur.
#
# Creates /opt/bunamateur/{releases,.env}, a PostgreSQL role + database,
# the systemd unit, and cloudflared ingress rules for 文.ngublag.com (primary)
# and bun.ngublag.com (alias).
# Safe to re-run: existing secrets in /opt/bunamateur/.env are never rotated.
#
# Usage: ./deploy/bootstrap-server.sh [user@host]
set -euo pipefail

host="${1:-ardfard@dalang}"
here="$(cd "$(dirname "$0")" && pwd)"
root=/opt/bunamateur
ssh_opts=(-o BatchMode=yes -o StrictHostKeyChecking=accept-new)

svc_tmp=$(ssh "${ssh_opts[@]}" "$host" "sudo install -d -o ardfard -g ardfard -m 755 '$root' '$root/releases' '$root/data' '$root/data/audio' && mktemp '$root/bunamateur.service.XXXXXX'")
trap 'ssh "${ssh_opts[@]}" "$host" "rm -f -- '\''$svc_tmp'\''" >/dev/null 2>&1 || true' EXIT
scp "${ssh_opts[@]}" -q "$here/bunamateur.service" "$host:$svc_tmp"

ssh "${ssh_opts[@]}" "$host" bash -s -- "$svc_tmp" <<'EOF'
set -euo pipefail
svc_tmp=$1
root=/opt/bunamateur
port=8040
hostname=xn--7dv.ngublag.com   # 文.ngublag.com (IDNA / punycode): primary, used in email links
aliases=(bun.ngublag.com)      # extra hostnames that serve the same site
hostnames=("$hostname" "${aliases[@]}")
origins=$(printf 'https://%s,' "${hostnames[@]}"); origins=${origins%,}
ingress=/etc/cloudflared/config.yml

sudo install -d -o ardfard -g ardfard -m 755 "$root" "$root/releases" "$root/data" "$root/data/audio"

# --- PostgreSQL -------------------------------------------------------------
if [[ ! -f $root/.env ]]; then
  db_pass="$(openssl rand -hex 24)"
  enc_key="$(openssl rand -hex 32)"
  if ! sudo -u postgres psql -tAc "SELECT 1 FROM pg_roles WHERE rolname='bunamateur'" | grep -q 1; then
    sudo -u postgres psql -v ON_ERROR_STOP=1 -c "CREATE ROLE bunamateur LOGIN PASSWORD '$db_pass'"
  else
    sudo -u postgres psql -v ON_ERROR_STOP=1 -c "ALTER ROLE bunamateur PASSWORD '$db_pass'"
  fi
  if ! sudo -u postgres psql -tAc "SELECT 1 FROM pg_database WHERE datname='bunamateur'" | grep -q 1; then
    sudo -u postgres createdb -O bunamateur bunamateur
  fi

  umask 077
  cat > "$root/.env" <<ENV
APP_ENV=production
HOST=127.0.0.1
PORT=$port
DATABASE_URL=postgres://bunamateur:$db_pass@127.0.0.1:5432/bunamateur
ENCRYPTION_KEY=$enc_key
APP_PUBLIC_URL=https://$hostname
ALLOWED_ORIGINS=$origins
COOKIE_SECURE=true
# cloudflared on loopback is the only client; it sets X-Forwarded-For.
TRUST_PROXY=true
SESSION_TTL_DAYS=30
# Switch to resend + RESEND_API_KEY to send real mail.
EMAIL_PROVIDER=log
EMAIL_FROM="BunAmateur <onboarding@resend.dev>"
RUST_LOG=bunamateur=info,tower_http=info
ENV
  echo "wrote $root/.env (new DB password + ENCRYPTION_KEY)"
else
  echo "$root/.env exists — leaving secrets untouched"
fi

# Keys added after the first bootstrap: append only if missing.
ensure() { grep -q "^$1=" "$root/.env" || { echo "$1=$2" >> "$root/.env"; echo "added $1 to .env"; }; }
ensure LOG_FORMAT json
ensure AUDIO_CACHE_DIR "$root/data/audio"
# /metrics is public behind the tunnel unless this is set.
ensure METRICS_BEARER_TOKEN "$(openssl rand -hex 24)"
# Every served hostname must be an allowed origin, or CORS/CSRF rejects it.
for h in "${hostnames[@]}"; do
  origin="https://$h"
  current=$(grep -E '^ALLOWED_ORIGINS=' "$root/.env" | tail -n 1 | cut -d= -f2- || true)
  if [[ ,"$current", == *,"$origin",* ]]; then
    continue
  fi
  if ! grep -q '^ALLOWED_ORIGINS=' "$root/.env"; then
    printf 'ALLOWED_ORIGINS=%s\n' "$origin" >> "$root/.env"
  elif [[ -z $current ]]; then
    sed -i "s|^ALLOWED_ORIGINS=.*|ALLOWED_ORIGINS=$origin|" "$root/.env"
  else
    sed -i "s|^ALLOWED_ORIGINS=.*|ALLOWED_ORIGINS=$current,$origin|" "$root/.env"
  fi
  echo "added $origin to ALLOWED_ORIGINS"
done

# --- systemd ----------------------------------------------------------------
sudo install -m 644 "$svc_tmp" /etc/systemd/system/bunamateur.service
rm -f -- "$svc_tmp"
sudo systemctl daemon-reload
sudo systemctl enable bunamateur >/dev/null

# --- cloudflared ingress ----------------------------------------------------
changed=false
for h in "${hostnames[@]}"; do
  h_re="^[[:space:]]*-?[[:space:]]*hostname:[[:space:]]*${h//./\\.}[[:space:]]*$"
  if ! sudo grep -Eq "$h_re" "$ingress"; then
    $changed || sudo cp -f "$ingress" "$ingress.bak.$(date +%Y%m%d%H%M%S)"
    # Insert before the catch-all 404 rule (must stay last).
    sudo sed -i "s|^  - service: http_status:404|  - hostname: $h\n    service: http://127.0.0.1:$port\n  - service: http_status:404|" "$ingress"
    if sudo grep -Eq "$h_re" "$ingress"; then
      echo "added $h -> 127.0.0.1:$port to cloudflared ingress"
      changed=true
    else
      echo "error: failed to insert $h into $ingress (expected '  - service: http_status:404' catch-all rule)" >&2
      exit 1
    fi
  else
    echo "cloudflared ingress for $h already present"
  fi
done
if $changed; then
  sudo cloudflared tunnel --config "$ingress" ingress validate
  sudo systemctl restart cloudflared
fi
EOF
