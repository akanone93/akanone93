# usage: wt-commit.sh <worktree dir name> <message file (WSL path)> <path>... — stage exactly these paths and commit with the repo's hooks.
export PATH="$HOME/.local/clang-shim:/usr/local/go/bin:$HOME/go/bin:$HOME/.cache/plux/flutter-3.47.5/bin:$HOME/.bun/bin:$HOME/.local/bin:/usr/bin:/bin"
cd "/mnt/d/personal/go/claude/plux3_cld/$1" || exit 2
# A worktree's .git file names a Windows path (gitdir: D:/...), which WSL git cannot follow.
export GIT_DIR="/mnt/d/personal/go/claude/plux3_cld/plux3/.git/worktrees/$1" GIT_WORK_TREE="$PWD"; shift
msg="$1"; shift
git add -- "$@" && git commit -F "$msg" 2>&1 | grep -E "Failed|- hook id|^\[|error" | tail -n 15
echo "COMMIT EXIT ${PIPESTATUS[0]}"; git log --oneline -1
