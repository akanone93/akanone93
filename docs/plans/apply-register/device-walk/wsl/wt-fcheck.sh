# usage: wt-fcheck.sh <worktree dir name> <package dir> <file>... — dart format (writes) then flutter analyze --fatal-infos.
export PATH="$HOME/.local/clang-shim:$HOME/.cache/plux/flutter-3.47.5/bin:$HOME/.local/bin:/usr/bin:/bin"
W="/mnt/d/personal/go/claude/plux3_cld/$1"; shift
cd "$W/$1" || exit 2; shift
dart format "$@"; echo "FORMAT EXIT $?"
flutter analyze --fatal-infos 2>&1 | tail -n 12; echo "ANALYZE EXIT ${PIPESTATUS[0]}"
