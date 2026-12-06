cd /mnt/d/personal/go/claude/plux3_cld/plux3
COMPOSE_PROFILES=functions,visual-diff docker compose -f deploy/compose/compose.yaml -f deploy/compose/compose.dev.yaml up -d --build --wait plux-server 2>&1 | grep -vE '^#[0-9]+ (sha256|extracting|DONE 0\.[0-9]s)' | tail -n 15
echo "REBUILD EXIT ${PIPESTATUS[0]}"
docker inspect plux-plux-server-1 --format 'started {{.State.StartedAt}} health {{.State.Health.Status}}'
