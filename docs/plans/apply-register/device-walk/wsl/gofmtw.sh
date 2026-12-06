# usage: gofmtw.sh <file>... — formats Go files in place (gofmt), from backend/.
export PATH="/usr/local/go/bin:$HOME/go/bin:/usr/bin:/bin"
cd /mnt/d/personal/go/claude/plux3_cld/plux3/backend || exit 2
gofmt -w "$@" && gofmt -l "$@"; echo "GOFMT EXIT $?"
