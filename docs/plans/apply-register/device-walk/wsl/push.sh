# Pushes the branch from WSL (the repo's pre-push hook runs here) with Windows' Git Credential Manager,
# never interactive: without a stored GitHub credential it fails instead of opening a sign-in window.
export PATH="$HOME/.local/clang-shim:/usr/local/go/bin:$HOME/go/bin:$HOME/.cache/plux/flutter-3.47.5/bin:$HOME/.local/bin:/usr/bin:/bin"
export GCM_INTERACTIVE=never GIT_TERMINAL_PROMPT=0
cd /mnt/d/personal/go/claude/plux3_cld/plux3 || exit 2
git -c credential.helper= -c 'credential.helper=!"/mnt/c/Program Files/Git/mingw64/bin/git-credential-manager.exe"' \
  push origin claude/adoring-ptolemy-gbb6w8 > /mnt/d/personal/go/claude/plux3_cld/driver/wsl/push-full.log 2>&1; tail -n 30 /mnt/d/personal/go/claude/plux3_cld/driver/wsl/push-full.log
echo "PUSH EXIT $(grep -q "^To https" /mnt/d/personal/go/claude/plux3_cld/driver/wsl/push-full.log && echo ok || echo failed)"
git status -sb | head -1
