#!/bin/sh
# Messages between the sessions of this repository. See coordination/README.md.
#   coord.sh inbox <area>     what waits for this area, and what came back to it
#   coord.sh list             all requests with their state
#   coord.sh new <title>      a new request from the template, with the next number
#   coord.sh check            tests the form of all requests
#   coord.sh send "<text>"    checks, commits and publishes the changes
#   coord.sh box              folder in which the shared files are edited
set -eu

BRANCH=coordination
REPO=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")
BOX=${COORD_BOX:-$(dirname "$REPO")/$(basename "$REPO")-coordination}
STATES="open asked accepted in_progress delivered closed declined withdrawn"

die() { echo "coord: $*" >&2; exit 1; }

sync() {
  git -C "$REPO" fetch -q origin "$BRANCH" || die "the branch '$BRANCH' cannot be fetched from origin"
  if [ ! -e "$BOX/.git" ]; then
    git -C "$REPO" worktree prune
    if git -C "$REPO" show-ref -q --verify "refs/heads/$BRANCH"; then
      git -C "$REPO" worktree add -q "$BOX" "$BRANCH"
    else
      git -C "$REPO" worktree add -q -b "$BRANCH" "$BOX" "origin/$BRANCH"
    fi
  fi
  git -C "$BOX" pull -q --rebase --autostash origin "$BRANCH" || die "changes on both sides: solve them in $BOX"
}

# field <file> <name>: value of a row in the table at the head of a request
field() { sed -n "s/^| $2 | \(.*\) |\$/\1/p" "$1" | head -n 1; }
state() { field "$1" State | tr ' ' '_'; }
title() { sed -n '1s/^# //p' "$1"; }
files() { find "$BOX/coordination/requests" -name 'CR-*.md' | sort; }

line() { printf '  %-12s %s\n               from %s to %s; needed before: %s\n               %s\n' \
  "$(state "$1")" "$(title "$1")" "$(field "$1" From)" "$(field "$1" To)" "$(field "$1" 'Needed before')" "$1"; }

inbox() {
  area=$1; todo=0; back=0
  echo "Waits for $area:"
  for f in $(files); do
    case "$(field "$f" To)" in "$area"*) case "$(state "$f")" in open|asked|accepted|in_progress) line "$f"; todo=1;; esac;; esac
  done
  [ $todo = 1 ] || echo "  nothing"
  echo "Came back to $area:"
  for f in $(files); do
    case "$(field "$f" From)" in "$area"*) case "$(state "$f")" in accepted|delivered|declined) line "$f"; back=1;; esac;; esac
  done
  [ $back = 1 ] || echo "  nothing"
  echo "Latest announcements:"
  sed -n '/^## Announcements/,$p' "$BOX/coordination/README.md" | grep '^| 2' | head -n 5 | sed 's/^/  /'
}

check() {
  bad=0; seen=" "
  for f in $(files); do
    n=$(basename "$f" | sed 's/^\(CR-[0-9]*\)-.*/\1/')
    case "$seen" in *" $n "*) echo "$n: number used twice; rename the newer file and its title to the next free number"; bad=1;; esac
    seen="$seen$n "
    case "$(title "$f")" in "$n "*) ;; *) echo "$n: the title does not begin with the number"; bad=1;; esac
    for k in From To Date State 'Needed before'; do
      [ -n "$(field "$f" "$k")" ] || { echo "$n: '$k' is missing"; bad=1; }
    done
    case " $STATES " in *" $(state "$f") "*) ;; *) echo "$n: unknown state '$(field "$f" State)'"; bad=1;; esac
    case "$(state "$f")" in accepted|in_progress|delivered)
      grep -q '^| D[0-9]* |.*| 20[0-9-]* |$' "$f" || { echo "$n: accepted without a dated decision of the maintainer"; bad=1; };;
    esac
  done
  return $bad
}

case "${1:-}" in
  box) sync; echo "$BOX" ;;
  inbox) [ -n "${2:-}" ] || die "name the area, for example: inbox platform"; sync; inbox "$2" ;;
  list) sync; for f in $(files); do line "$f"; done ;;
  check) sync; check && echo "all requests are well formed" ;;
  new)
    [ -n "${2:-}" ] || die "name the title"
    sync
    last=$(files | sed -n 's/.*CR-0*\([0-9][0-9]*\)-.*/\1/p' | sort -n | tail -n 1)
    num=$(printf 'CR-%04d' $((${last:-0} + 1)))
    slug=$(printf '%s' "$2" | tr '[:upper:]' '[:lower:]' | sed 's/[^a-z0-9]\{1,\}/-/g; s/^-//; s/-$//')
    f="$BOX/coordination/requests/$num-$slug.md"
    { echo "# $num $2"; sed 1d "$BOX/coordination/TEMPLATE.md"; } | sed "s/YYYY-MM-DD/$(date -u +%F)/" > "$f"
    echo "$f" ;;
  send)
    [ -n "${2:-}" ] || die "say in one line what is new"
    sync; check || die "not sent"
    git -C "$BOX" add coordination
    git -C "$BOX" diff --cached --quiet || git -C "$BOX" commit -q -m "docs(coordination): $2" ${3:+-m "$3"}
    for wait in 0 2 4 8 16; do
      sleep $wait
      git -C "$BOX" pull -q --rebase origin "$BRANCH" || die "changes on both sides: solve them in $BOX"
      # Two sessions may have taken the same number at the same time.
      check || die "not sent: correct the lines above and send again"
      if git -C "$BOX" push -q origin "HEAD:$BRANCH"; then echo "sent"; exit 0; fi
    done
    die "could not be published; the change is committed in $BOX" ;;
  *) sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'; exit 1 ;;
esac
