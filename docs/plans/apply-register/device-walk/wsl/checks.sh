export PATH="$HOME/.local/clang-shim:/usr/local/go/bin:$HOME/go/bin:$HOME/.cache/plux/flutter-3.47.5/bin:$HOME/.local/bin:/usr/bin:/bin"
cd /mnt/d/personal/go/claude/plux3_cld/plux3
echo "== dart format"; dart format --output=none --set-exit-if-changed apps/plux_dev/lib/src/connect_screen.dart apps/plux_dev/test/dev_app_test.dart; echo "exit $?"
echo "== gofmt"; gofmt -l backend/internal/devsession/follow.go backend/internal/devsession/follow_report_integration_test.go; echo "exit $?"
echo "== golangci-lint"; (cd backend && golangci-lint run ./internal/devsession/... 2>&1 | tail -n 15); echo "exit ${PIPESTATUS[0]}"
echo "== flutter analyze"; (cd apps/plux_dev && flutter analyze --fatal-infos 2>&1 | tail -n 15); echo "exit $?"
