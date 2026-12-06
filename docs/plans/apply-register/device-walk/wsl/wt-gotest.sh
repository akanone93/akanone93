# usage: wt-gotest.sh <worktree dir name> <go package> [run regexp] — go test in a worktree against the test database, then gofmt+lint.
export PATH="$HOME/.local/clang-shim:/usr/local/go/bin:$HOME/go/bin:$HOME/.local/bin:/usr/bin:/bin"
url=$(cd /mnt/d/personal/go/claude/plux3_cld/plux3 && make -s test-db 2>/dev/null | grep -o 'postgres://[^ ]*' | tail -1)
W="/mnt/d/personal/go/claude/plux3_cld/$1"
cd "$W/backend" || exit 2
PLUX_TEST_DATABASE_URL="$url" go test -count=1 ${3:+-run "$3"} "$2" 2>&1 | grep -E "^(ok|FAIL|---|panic)|_test.go:[0-9]+:" | head -n 40
echo "GO TEST EXIT ${PIPESTATUS[0]}"
gofmt -l "${2#./}"; golangci-lint run "$2" 2>&1 | tail -n 10; echo "LINT EXIT ${PIPESTATUS[0]}"
