# usage: gotest-pkgs.sh <package>... — runs whole Go packages against the throwaway test database, then lints them.
export PATH="$HOME/.local/clang-shim:/usr/local/go/bin:$HOME/go/bin:$HOME/.local/bin:/usr/bin:/bin"
cd /mnt/d/personal/go/claude/plux3_cld/plux3
url=$(make -s test-db 2>/dev/null | grep -o 'postgres://[^ ]*' | tail -1)
[ -n "$url" ] || { echo "no test database URL"; exit 2; }
cd backend
PLUX_TEST_DATABASE_URL="$url" go test -count=1 "$@" 2>&1 | grep -E "^(ok|FAIL|---|panic)|_test.go:[0-9]+:" | head -n 60
echo "GO TEST EXIT ${PIPESTATUS[0]}"
gofmt -l $(for p in "$@"; do echo "${p#./}"; done); echo "gofmt done"
golangci-lint run "$@" 2>&1 | tail -n 20; echo "LINT EXIT ${PIPESTATUS[0]}"
