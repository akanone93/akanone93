# usage: wt-ftest.sh <worktree dir name> <package dir> <flutter test args...> — flutter test in a worktree (WSL).
export PATH="$HOME/.local/clang-shim:/usr/local/go/bin:$HOME/go/bin:$HOME/.cache/plux/flutter-3.47.5/bin:$HOME/.local/bin:/usr/bin:/bin"
W="/mnt/d/personal/go/claude/plux3_cld/$1"; shift
cd "$W/$1" || exit 2; shift
LOG="$W/.ftest.log"
flutter test "$@" > "$LOG" 2>&1; code=$?
grep -E "Expected|Actual|Which|\[E\]|Error:|error:|All tests passed|Some tests failed" "$LOG" | tail -n 40
echo "FLUTTER TEST EXIT $code (full log: $LOG)"
