S=/tmp/claude-0/s/641123488817/scratchpad; . $S/env.sh; . $S/envb.sh; export CARGO_TARGET_DIR=$S/tmut PATH=$S/mut/bin:$PATH
export CARGO_NET_OFFLINE=true; cd $S/mt/wallet/backend; echo "== $1"; cargo mutants --in-place -p $1 -o $S/mo-$1 --no-shuffle --colors never ${2:+$2 "$3"} ${4:+$4 "$5"} 2>&1 | grep -v "^ok"
