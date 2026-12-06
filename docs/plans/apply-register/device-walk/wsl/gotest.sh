# usage: gotest.sh <package> <run regexp> — runs one Go test against the throwaway test database.
export PATH="/usr/local/go/bin:$HOME/go/bin:/usr/bin:/bin"
cd /mnt/d/personal/go/claude/plux3_cld/plux3
url=$(make -s test-db 2>/dev/null | grep -o 'postgres://[^ ]*' | tail -1)
[ -n "$url" ] || { echo "no test database URL"; make test-db; exit 2; }
cd backend
PLUX_TEST_DATABASE_URL="$url" go test -count=1 -run "$2" "$1" 2>&1 | tail -n 40
echo "GO TEST EXIT ${PIPESTATUS[0]}"
