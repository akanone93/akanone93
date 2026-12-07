# usage: commit.sh <message file> <path>... — stages exactly these paths and commits with the repo's hooks.
export PATH="/usr/local/go/bin:$HOME/go/bin:$HOME/.cache/plux/flutter-3.47.5/bin:$HOME/.bun/bin:$HOME/.local/bin:/usr/bin:/bin"
cd /mnt/d/personal/go/claude/plux3_cld/plux3 || exit 2
msg="$1"; shift
git add -- "$@" && git commit -F "$msg" 2>&1 | tail -n 25
echo "COMMIT EXIT ${PIPESTATUS[0]}"
git log --oneline -1
