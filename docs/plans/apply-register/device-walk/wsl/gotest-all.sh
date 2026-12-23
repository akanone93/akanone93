export PATH="/usr/local/go/bin:$HOME/go/bin:/usr/bin:/bin"
cd /mnt/d/personal/go/claude/plux3_cld/plux3
make -s go-test > /mnt/d/personal/go/claude/plux3_cld/driver/wsl/go-test.log 2>&1
echo "GO-TEST EXIT $?" >> /mnt/d/personal/go/claude/plux3_cld/driver/wsl/go-test.log
