#!/bin/bash
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
# order.sh <name> [start]: makes the worktree and the full order /tmp/wallet-orders/<name>.md from wallet/areas/orders/o-<name>.md.
# Lines "@pack …", "@api …", "@note …", "@lines file a,b" are replaced by the text they name. Run it in the main checkout, on the branch of the area.
R=$(git rev-parse --show-toplevel); O=$R/wallet/scripts/orders; mkdir -p /tmp/wallet-orders; out=/tmp/wallet-orders/$1.md; area=$(git branch --show-current)
in=$R/wallet/areas/orders/o-$1.md; W=$(sed -n 's/^@w //p' $in | head -1); name=$(basename $W)
[ -d $W ] || git worktree add -q -b work/$name $W $area || git worktree add -q $W work/$name
g=wallet/backend/kit/contract/src/modules.rs # generated: a conflict in it alone is solved by writing it again
if [ -z "$(git -C $W status --short)" ] && ! git -C $W merge -q --no-edit $area; then
 [ "$(git -C $W diff --name-only --diff-filter=U)" = $g ] || { echo "conflict in $W: solve it first"; exit 1; }
 git -C $W checkout -q --ours $g && make -s -C $W wallet-registers | tail -1 && git -C $W add wallet && git -C $W commit -q --no-edit || exit 1
fi
cp $O/RULES.md $out
while IFS= read -r l; do case "$l" in
 "@pack "*) echo; eval python3 $O/pack.py ${l#@pack };;
 "@api "*) (cd $W && $O/api.sh ${l#@api });;
 "@note "*) echo; cat $W/${l#@note };;
 "@lines "*) set -- ${l#@lines }; echo "== $1 $2"; sed -n "$2p" $W/$1;;
 "@w "*) ;;
 *) echo "$l";; esac; done < $in >> $out; wc -c $out
