# usage: wt-bun.sh <worktree dir name> <test path relative to studio/>... — bun test in a worktree's Studio (WSL), from studio/ so bunfig's preload applies.
export PATH="$HOME/.bun/bin:/usr/local/go/bin:$HOME/.local/bin:/usr/bin:/bin"
W="/mnt/d/personal/go/claude/plux3_cld/$1"; shift
cd "$W/studio" || exit 2
LOG="$W/.bun.log"
bun test "$@" > "$LOG" 2>&1; code=$?
grep -E "\(fail\)|error:|Expected|Received|^ *[0-9]+ (pass|fail)" "$LOG" | tail -n 40
echo "BUN TEST EXIT $code (full log: $LOG)"
