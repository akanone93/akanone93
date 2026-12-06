# usage: golint.sh <package dir under backend> — gofmt and golangci-lint for one Go package.
export PATH="/usr/local/go/bin:$HOME/go/bin:$HOME/.local/bin:/usr/bin:/bin"
cd /mnt/d/personal/go/claude/plux3_cld/plux3/backend || exit 2
echo "== gofmt"; gofmt -l "$1"; echo "gofmt done"
echo "== golangci-lint"; golangci-lint run "./$1/..." 2>&1 | tail -n 20; echo "LINT EXIT ${PIPESTATUS[0]}"
