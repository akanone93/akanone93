# RECREATE-LOCALLY §5–§7 in one go, AFTER the maintainer has approved `plux login` in Studio
# (Organisation: Apply Register). Run in WSL:  bash /mnt/d/personal/go/claude/plux3_cld/driver/wsl/after-login.sh
# Sensitive values are generated locally and never printed. Production asks for a fresh step-up:
# if a production step is refused, run `plux login` again (approve in Studio) and rerun this script.
set -u
export PATH="$HOME/bin:$HOME/.cargo/bin:/usr/local/go/bin:$HOME/go/bin:/usr/bin:/bin"
R=/mnt/d/personal/go/claude/plux3_cld/plux3
export SSL_CERT_FILE="$R/deploy/compose/.secrets/ca/ca.crt" PLUX_SDK="$R/sdk/fn/plux-fn"
cd /mnt/d/personal/go/claude/plux3_cld/ar-kit/handoff/apply-register/project || exit 2

# §5: plux.json points at this stack (the kit's original is kept as plux.json.kit-original).
[ -f plux.json.kit-original ] || cp plux.json plux.json.kit-original
printf '{\n  "server": "https://localhost:8080",\n  "organization": "01a2478a-6a15-7294-a680-f151bed2e9d4",\n  "app": "01a2478e-d2fd-727c-bdc0-ce62e16bf8a4",\n  "environment": "development"\n}\n' > plux.json

ok=0; fail=0
step() { if "$@" >/tmp/after-login.out 2>&1; then ok=$((ok+1)); echo "✓ $*" | cut -c1-110; else fail=$((fail+1)); echo "✗ $* — $(tail -n 2 /tmp/after-login.out | tr '\n' ' ' | cut -c1-200)"; fi; }

# §6: configuration values, all six in all three environments (the archive's setup list names them all).
for env in development staging production; do
  step plux config set feeTable --tier live --value '{"standard":{"base":"2.50","perPage":"0.10"},"premium":{"base":"5.00","perPage":"0.05"}}' --env "$env"
  step plux config set supportPhone --tier live --value '+1 555 555 0199' --env "$env"
  step plux config set ratesEURUSD --tier live --type decimal --strict --value 1.0825 --env "$env"
  step plux config set payeeIbanRelief --tier server-bound --value DE89370400440532013000 --env "$env"
  printf 'dev-partner-key' | step plux config set AR_PARTNER_KEY --tier server-bound --sensitive --value-stdin --env "$env"
  openssl rand -base64 32 | tr -d '\n' | step plux config set PASS_SIGNING_KEY --tier server-bound --sensitive --value-stdin --env "$env"
done

# §7: the 13 functions with alias stable, development first (what the Dev app needs), then staging and production.
for env in development staging production; do
  for f in $(ls functions); do step plux fn deploy "$f" --env "$env" --alias stable; done
done
step plux fn triggers create --function reminders.daily --alias stable --cron @daily --tz Europe/Berlin --input '{"limit": 100}'

echo "done: $ok steps passed, $fail failed"
