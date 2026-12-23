export PATH="$HOME/.local/clang-shim:/usr/local/go/bin:$HOME/go/bin:$HOME/.cache/plux/flutter-3.47.5/bin:/usr/bin:/bin"
cd /mnt/d/personal/go/claude/plux3_cld/plux3/apps/plux_dev && flutter test --coverage > /tmp/cover-dev.log 2>&1; echo "flutter test exit $?"; tail -n 2 /tmp/cover-dev.log
cd /mnt/d/personal/go/claude/plux3_cld/plux3 && go run ./tools/cmd/covgate -kind dart apps/plux_dev/coverage/lcov.info 2>&1 | tail -n 8
