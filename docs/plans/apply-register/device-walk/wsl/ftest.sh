# usage: ftest.sh <package dir relative to repo> <flutter test args...>; full log in scratchpad/ftest.log
export PATH="$HOME/.local/clang-shim:/usr/local/go/bin:$HOME/go/bin:$HOME/.cache/plux/flutter-3.47.5/bin:$HOME/.bun/bin:$HOME/.local/bin:$HOME/.cargo/bin:/usr/bin:/bin"
LOG=/mnt/d/personal/go/claude/plux3_cld/driver/wsl/ftest.log
cd "/mnt/d/personal/go/claude/plux3_cld/plux3/$1" || exit 2
shift
flutter test "$@" > "$LOG" 2>&1
code=$?
grep -vE 'available\)|^\s*$' "$LOG" | tail -n 70
echo "FLUTTER TEST EXIT $code"
