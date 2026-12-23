# usage: wt-studio-fmt.sh <worktree dir name> — the studio-format hook's command in a worktree (WSL); errors only.
export PATH="$HOME/.bun/bin:/usr/local/go/bin:$HOME/.local/bin:/usr/bin:/bin"
cd "/mnt/d/personal/go/claude/plux3_cld/$1" || exit 2
LOG="/mnt/d/personal/go/claude/plux3_cld/$1/.fmt.log"
make -s studio-fmt > "$LOG" 2>&1; code=$?
grep -B2 -A12 "×" "$LOG" | head -n 60
grep -E "^Found|^Checked" "$LOG"
echo "STUDIO FMT EXIT $code (full log: $LOG)"
