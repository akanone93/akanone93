export PATH="/usr/local/go/bin:/usr/bin:/bin"
cd /mnt/d/personal/go/claude/plux3_cld/plux3 && go run ./tools/cmd/covgate -kind dart apps/plux_dev/coverage/lcov.info > /tmp/covgate.txt 2>&1
code=$?
grep -E "apps/plux_dev|✗|FAIL|below" /tmp/covgate.txt | head -5
echo "covgate exit $code"
