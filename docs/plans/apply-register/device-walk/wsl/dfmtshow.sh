# usage: dfmtshow.sh <package dir> <file> <out> — writes dart format's output for one file to <out> (a WSL path).
export PATH="$HOME/.cache/plux/flutter-3.47.5/bin:/usr/bin:/bin"
cd "/mnt/d/personal/go/claude/plux3_cld/plux3/$1" || exit 2
dart format --output=show "$2" > "$3" 2>/dev/null; echo "SHOW EXIT $?"
