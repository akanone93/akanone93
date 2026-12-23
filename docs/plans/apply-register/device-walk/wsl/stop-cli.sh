# Stops after-login.sh and any plux config/fn command it started.
for p in $(pgrep -f "after-login.sh|bin/plux config|plux config set|plux fn deploy"); do kill "$p" 2>/dev/null; done
sleep 1
pgrep -af "after-login|plux config|plux fn" || echo none-left
