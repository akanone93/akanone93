. /tmp/claude-0/s/641123488817/scratchpad/env.sh; . /tmp/claude-0/s/641123488817/scratchpad/envb.sh
cd /home/user/akanone93/wallet/backend
a=""; for p in "$@"; do a="$a -p $p"; done
cargo clippy --offline -q $a --all-targets --keep-going --message-format short -- -D warnings 2>&1 | tail -40; echo CLIPPY-END
