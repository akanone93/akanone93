S=/tmp/claude-0/s/641123488817/scratchpad; . $S/env.sh; . $S/envb.sh; cd /home/user/akanone93/wallet/backend
for f in ../registers/parts/*.crates; do n=$(basename $f .crates); case $n in guard|staff-configuration) continue;; esac
 case $n in api|connector-sample|connector-sms-http|connector-screening-http) q=$n;; staff-access|staff-configuration) q=$(grep '^name' parts/staffing/Cargo.toml | head -1 | cut -d'"' -f2);; *) q=$n-part;; esac
 T=$(cargo tree -p $q -e normal --prefix none --format '{lib}' --offline 2>/dev/null | awk 'NF{print $1}' | LC_ALL=C sort -u); [ -n "$T" ] || { echo "$n: no tree"; continue; }
 grep -v '^#' $f | diff - <(echo "$T") | grep '^[<>]' | tr '\n' ' ' | sed "s/^/$n: /;s/$/\n/"
 [ "$1" = write ] && { grep '^#' $f; echo "$T"; } > $S/l.tmp && cp $S/l.tmp $f
done; true
