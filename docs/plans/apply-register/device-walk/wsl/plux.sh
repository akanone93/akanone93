# usage: plux.sh <args...> — runs the CLI from KIT/project with the stack's CA and the pinned SDK.
export PATH="$HOME/bin:$HOME/.cargo/bin:/usr/local/go/bin:$HOME/go/bin:/usr/bin:/bin"
R=/mnt/d/personal/go/claude/plux3_cld/plux3
export SSL_CERT_FILE="$R/deploy/compose/.secrets/ca/ca.crt" PLUX_SDK="$R/sdk/fn/plux-fn"
cd /mnt/d/personal/go/claude/plux3_cld/ar-kit/handoff/apply-register/project || exit 2
plux "$@"
