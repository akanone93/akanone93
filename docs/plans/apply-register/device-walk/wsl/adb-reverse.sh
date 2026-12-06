# Keeps adb reverse tcp:8080 on the phone, with Windows' adb (the repository's watcher, as make dev runs it).
export ADB=/mnt/c/Users/Alpha/AppData/Local/Android/SDK/platform-tools/adb.exe
exec /mnt/d/personal/go/claude/plux3_cld/plux3/scripts/adb-reverse-watch.sh 8080
