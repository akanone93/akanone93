# usage: wt-i18n.sh <worktree dir name> [compile] — lingui extract (and optionally a strict compile) in a worktree's Studio (WSL).
export PATH="$HOME/.bun/bin:$HOME/.local/bin:/usr/bin:/bin"
cd "/mnt/d/personal/go/claude/plux3_cld/$1/studio" || exit 2
bun --bun apps/web/node_modules/.bin/lingui extract --clean --overwrite 2>&1 | tail -n 12; echo "EXTRACT EXIT ${PIPESTATUS[0]}"
if [ "$2" = compile ]; then
  bun --bun apps/web/node_modules/.bin/lingui compile --strict 2>&1 | tail -n 12; echo "COMPILE EXIT ${PIPESTATUS[0]}"
  rm -f apps/web/src/locales/*/messages.js
fi
