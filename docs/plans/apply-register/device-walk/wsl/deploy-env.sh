# usage: deploy-env.sh <env> — RECREATE-LOCALLY §7 for one environment: the 13 functions with alias stable.
set -u
export PATH="$HOME/bin:$HOME/.cargo/bin:/usr/local/go/bin:$HOME/go/bin:/usr/bin:/bin"
R=/mnt/d/personal/go/claude/plux3_cld/plux3
export SSL_CERT_FILE="$R/deploy/compose/.secrets/ca/ca.crt" PLUX_SDK="$R/sdk/fn/plux-fn"
cd /mnt/d/personal/go/claude/plux3_cld/ar-kit/handoff/apply-register/project || exit 2
env="$1"; ok=0; fail=0
for f in $(ls functions); do
  if plux fn deploy "$f" --env "$env" --alias stable >"/tmp/deploy-$f.out" 2>&1; then
    ok=$((ok+1)); echo "OK $f: $(tail -n 1 "/tmp/deploy-$f.out" | cut -c1-140)"
  else
    fail=$((fail+1)); echo "FAIL $f: $(tail -n 3 "/tmp/deploy-$f.out" | tr '\n' ' ' | cut -c1-300)"
  fi
done
echo "done $env: $ok deployed, $fail failed"
