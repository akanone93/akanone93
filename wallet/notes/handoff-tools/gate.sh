S=/tmp/claude-0/s/641123488817/scratchpad; . $S/env.sh; . $S/envb.sh
cd /home/user/akanone93/wallet/backend; cargo fmt --all
WALLET_PICTURE=add cargo test -p reqcheck --test rules > $S/g0.log 2>&1
cargo test --no-fail-fast -p reqcheck > $S/g.log 2>&1; echo "reqcheck $?"
grep -aE "FAILED|panicked" -A6 $S/g.log | cut -c1-900 | head -${N:-70}
