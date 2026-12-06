# usage: wt-studio-check.sh <worktree dir name> <file relative to studio/>... — Biome on the files, the strict catalogue compile and the Studio type-check (WSL).
export PATH="$HOME/.bun/bin:$HOME/.local/bin:/usr/bin:/bin"
cd "/mnt/d/personal/go/claude/plux3_cld/$1/studio" || exit 2; shift
bunx biome check "$@" 2>&1 | tail -n 25; echo "BIOME EXIT ${PIPESTATUS[0]}"
bun --bun apps/web/node_modules/.bin/lingui compile --strict 2>&1 | tail -n 8; echo "COMPILE EXIT ${PIPESTATUS[0]}"
rm -f apps/web/src/locales/*/messages.js
bun run typecheck 2>&1 | tail -n 20; echo "TYPECHECK EXIT ${PIPESTATUS[0]}"
