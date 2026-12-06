# usage: config-env.sh <env> — RECREATE-LOCALLY §6's six configuration values for one environment. Each command
# asks for its own step-up; its link goes to driver/stepups.log for stepup-relay.mjs. Sensitive values are never printed.
set -u
export PATH="$HOME/bin:$HOME/.cargo/bin:/usr/local/go/bin:$HOME/go/bin:/usr/bin:/bin"
R=/mnt/d/personal/go/claude/plux3_cld/plux3
export SSL_CERT_FILE="$R/deploy/compose/.secrets/ca/ca.crt"
cd /mnt/d/personal/go/claude/plux3_cld/ar-kit/handoff/apply-register/project || exit 2
env="$1"; LOG=/mnt/d/personal/go/claude/plux3_cld/driver/stepups.log; ok=0; fail=0
run() { # name, then the command; stdin passes through
  local name="$1"; shift
  if "$@" >>"$LOG" 2>&1; then ok=$((ok+1)); echo "OK $name $env" | tee -a "$LOG"; else fail=$((fail+1)); echo "FAIL $name $env: $(tail -n 2 "$LOG" | tr '\n' ' ' | cut -c1-240)" | tee -a "$LOG"; fi
}
run feeTable plux config set feeTable --tier live --value '{"standard":{"base":"2.50","perPage":"0.10"},"premium":{"base":"5.00","perPage":"0.05"}}' --env "$env"
run supportPhone plux config set supportPhone --tier live --value '+1 555 555 0199' --env "$env"
run ratesEURUSD plux config set ratesEURUSD --tier live --type decimal --strict --value 1.0825 --env "$env"
run payeeIbanRelief plux config set payeeIbanRelief --tier server-bound --value DE89370400440532013000 --env "$env"
printf 'dev-partner-key' | run AR_PARTNER_KEY plux config set AR_PARTNER_KEY --tier server-bound --sensitive --value-stdin --env "$env"
openssl rand -base64 32 | tr -d '\n' | run PASS_SIGNING_KEY plux config set PASS_SIGNING_KEY --tier server-bound --sensitive --value-stdin --env "$env"
echo "CONFIG DONE $env: $ok set, $fail failed" | tee -a "$LOG"
