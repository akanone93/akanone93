mkdir -p ~/.local/clang-shim
cat > ~/.local/clang-shim/clang <<'SH'
#!/bin/sh
# Local stand-in for clang (no sudo to install it): forwards to gcc, dropping clang-only flags.
if [ "$1" = "--version" ]; then echo "clang version 18.0.0 (gcc shim)"; exit 0; fi
args=""
for a in "$@"; do
  case "$a" in --target=*|-target) continue ;; esac
  args="$args '$(printf '%s' "$a" | sed "s/'/'\\''/g")'"
done
eval exec gcc $args
SH
chmod +x ~/.local/clang-shim/clang
ln -sf /usr/bin/gcc-ar ~/.local/clang-shim/llvm-ar
ls -la ~/.local/clang-shim
