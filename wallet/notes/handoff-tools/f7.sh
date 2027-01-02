. /tmp/claude-0/s/641123488817/scratchpad/env.sh; . /tmp/claude-0/s/641123488817/scratchpad/envb.sh
while pgrep -f f6.sh >/dev/null; do sleep 1; done
bash /tmp/claude-0/s/641123488817/scratchpad/lists.sh write
N=60 sh /tmp/claude-0/s/641123488817/scratchpad/gate.sh
cd /home/user/akanone93
for t in wallet-registers-check wallet-fmt-check reuse-lint spec-lint; do make $t > /tmp/claude-0/s/641123488817/scratchpad/m-$t.log 2>&1; echo "$t $?"; done
echo DONE
