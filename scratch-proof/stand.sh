#!/usr/bin/env bash
# Scratch, never merged (#1574): a stand-in for a pinned file, its pin, and (when up) a TLS server
# for it that the runner trusts.   usage: stand.sh <up|down> <NAME>
# up: https://127.0.0.1:8443/standin answers; down: https://127.0.0.1:9/standin refuses.
set -eu
mode=$1
name=$2
cd "$RUNNER_TEMP"
printf 'a stand-in for a pinned file, run %s\n' "$GITHUB_RUN_ID" > standin
sha=$(sha256sum standin | cut -d' ' -f1)
if [ "$mode" = up ]; then
  openssl req -x509 -newkey rsa:2048 -nodes -keyout key.pem -out cert.pem -days 1 \
    -subj "/CN=127.0.0.1" -addext "subjectAltName=IP:127.0.0.1" 2>/dev/null
  sudo cp cert.pem /usr/local/share/ca-certificates/stand.crt
  sudo update-ca-certificates >/dev/null
  cp "$GITHUB_WORKSPACE/scratch-proof/serve.py" serve.py
  : > seen.log
  python3 serve.py standin 8443 seen.log &
  sleep 1
  port=8443
else
  port=9
fi
printf '%s_VERSION=1\n%s_URL=https://127.0.0.1:%s/standin\n%s_SHA256=%s\n' "$name" "$name" "$port" "$name" "$sha" > stand.pin
echo "stand-in sha256 $sha; pin:"
cat stand.pin
