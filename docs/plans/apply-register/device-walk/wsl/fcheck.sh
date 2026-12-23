# usage: fcheck.sh <package dir> <file>... — dart format check of the files, then flutter analyze --fatal-infos.
export PATH="$HOME/.local/clang-shim:/usr/local/go/bin:$HOME/.cache/plux/flutter-3.47.5/bin:$HOME/.local/bin:/usr/bin:/bin"
cd "/mnt/d/personal/go/claude/plux3_cld/plux3/$1" || exit 2
shift
dart format --output=none --set-exit-if-changed "$@"; echo "FORMAT EXIT $?"
flutter analyze --fatal-infos 2>&1 | tail -n 15; echo "ANALYZE EXIT ${PIPESTATUS[0]}"
