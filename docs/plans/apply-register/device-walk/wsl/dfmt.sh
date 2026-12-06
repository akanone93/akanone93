# usage: dfmt.sh <package dir> <file>... — formats Dart files in place.
export PATH="$HOME/.cache/plux/flutter-3.47.5/bin:/usr/bin:/bin"
cd "/mnt/d/personal/go/claude/plux3_cld/plux3/$1" || exit 2
shift
dart format "$@"; echo "FORMAT EXIT $?"
