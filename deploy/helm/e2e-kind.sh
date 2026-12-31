#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: Apache-2.0

# `make e2e-kind` (DEP-003, DEP-004): installs the chart on a throwaway kind
# cluster with its dependencies and checks it:
#
#   1. the CloudNativePG operator at the pinned release, its manifest verified
#      against a pinned SHA-256 before it is applied;
#   2. the chart with ci/kind-values.yaml and the locally built server image:
#      three PostgreSQL instances, Valkey with Sentinel, SeaweedFS, the api,
#      worker, fnrunner and egress roles (two replicas each);
#   3. `helm test` (the api answers ready and refuses an unauthenticated
#      manifest request);
#   4. the ussd role (ci/kind-ussd-values.yaml): it starts, asks for its
#      enrolment, is not ready before it, is enrolled through the API as an
#      administrator does, and then answers; from here on `helm test` covers it;
#   5. a rolling upgrade, whose pre-upgrade hook migrates the database, then
#      `helm test` again;
#   6. failover: the Valkey master and the PostgreSQL primary are deleted, the
#      installation recovers and `helm test` passes again.
#
# Needs Docker, kind, helm, kubectl, openssl and Go (for the CLI). The cluster is deleted at the end;
# E2E_KEEP=1 keeps it.
set -Eeuo pipefail
# The failing line and command, printed last so a CI log shows it first.
trap 'failed_at="line $LINENO: $BASH_COMMAND"' ERR

HELM=${HELM:-helm}
KIND=${KIND:-kind}
KUBECTL=${KUBECTL:-kubectl}
CLUSTER=${E2E_CLUSTER:-plux-e2e}
NAMESPACE=plux
IMAGE=${E2E_IMAGE:-plux-server:e2e}
CNPG_VERSION=${CNPG_VERSION:?set CNPG_VERSION}
CNPG_SHA256=${CNPG_SHA256:?set CNPG_SHA256}

here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
chart=$here/plux
work=$(mktemp -d)
pids=()

fail() { echo "✗ $*" >&2; exit 1; }

for tool in docker "$KIND" "$HELM" "$KUBECTL" openssl curl sha256sum; do
	command -v "$tool" >/dev/null || fail "$tool is required"
done
docker info >/dev/null 2>&1 || fail "the Docker daemon is not running"

diagnostics() {
	echo "── diagnostics" >&2
	# Why pods are not running: the warning events and the description of
	# every pod that is neither running nor finished, in every namespace.
	echo "── warning events" >&2
	"$KUBECTL" get events -A --field-selector type=Warning --sort-by=.lastTimestamp 2>/dev/null | tail -n 40 >&2 || true
	"$KUBECTL" get pods -A --field-selector=status.phase!=Running,status.phase!=Succeeded \
		-o custom-columns=NS:.metadata.namespace,NAME:.metadata.name --no-headers 2>/dev/null |
		while read -r ns name; do
			echo "── describe $ns/$name" >&2
			"$KUBECTL" --namespace "$ns" describe pod "$name" 2>/dev/null | sed -n '/^Events:/,$p' >&2 || true
		done
	"$KUBECTL" get pods,pvc,cluster.postgresql.cnpg.io -A -o wide >&2 || true
	"$KUBECTL" --namespace "$NAMESPACE" describe pods >&2 || true
	for pod in $("$KUBECTL" --namespace "$NAMESPACE" get pods -o name 2>/dev/null); do
		echo "── logs $pod" >&2
		"$KUBECTL" --namespace "$NAMESPACE" logs "$pod" --all-containers --tail=60 >&2 || true
	done
}

cleanup() {
	status=$?
	if [ "$status" -ne 0 ]; then
		diagnostics
		echo "✗ failed at ${failed_at:-an unknown point} (exit $status)" >&2
	fi
	for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
	if [ -z "${E2E_KEEP:-}" ]; then "$KIND" delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true; fi
	rm -rf "$work"
	exit "$status"
}
trap cleanup EXIT

# Every helm and kubectl call talks to the kind cluster through a kubeconfig of
# its own, never to whatever cluster the caller's environment points at.
export KUBECONFIG=$work/kubeconfig

echo "── cluster $CLUSTER"
"$KIND" delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true
"$KIND" create cluster --name "$CLUSTER" --kubeconfig "$KUBECONFIG" --wait 180s
"$KUBECTL" version >/dev/null 2>&1 || fail "the kind cluster $CLUSTER is not reachable with the kubeconfig $KUBECONFIG"
"$KIND" load docker-image "$IMAGE" --name "$CLUSTER"

echo "── CloudNativePG $CNPG_VERSION"
manifest=$work/cnpg.yaml
curl -fsSL --retry 5 -o "$manifest" \
	"https://github.com/cloudnative-pg/cloudnative-pg/releases/download/v$CNPG_VERSION/cnpg-$CNPG_VERSION.yaml"
echo "$CNPG_SHA256  $manifest" | sha256sum -c - >/dev/null || fail "cnpg-$CNPG_VERSION.yaml does not match its pinned SHA-256"
"$KUBECTL" apply --server-side -f "$manifest" >/dev/null
"$KUBECTL" --namespace cnpg-system rollout status deployment/cnpg-controller-manager --timeout=300s

echo "── install"
"$KUBECTL" create namespace "$NAMESPACE"
repository=${IMAGE%:*}
tag=${IMAGE##*:}
values=(-f "$chart/ci/kind-values.yaml")
apply() {
	"$HELM" upgrade --install plux "$chart" --namespace "$NAMESPACE" "${values[@]}" \
		--set image.repository="$repository" --set image.tag="$tag" --set image.pullPolicy=Never "$@"
}
install() { apply --wait --timeout 15m "$@"; }
install
"$KUBECTL" --namespace "$NAMESPACE" wait --for=condition=Ready cluster/plux-pg --timeout=300s

test_chart() { "$HELM" test plux --namespace "$NAMESPACE" --logs --timeout 5m; }
echo "── helm test"
test_chart

echo "── the ussd role"
k() { "$KUBECTL" --namespace "$NAMESPACE" "$@"; }
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 1 -subj /CN=ussd.example.com \
	-addext subjectAltName=DNS:ussd.example.com -keyout "$work/ussd.key" -out "$work/ussd.crt" 2>/dev/null
k create secret tls plux-ussd-tls --cert="$work/ussd.crt" --key="$work/ussd.key"
k apply -f - <<'YAML'
apiVersion: v1
kind: PersistentVolumeClaim
metadata: {name: plux-ussd-runtime}
spec:
  accessModes: [ReadWriteOnce]
  resources: {requests: {storage: 16Mi}}
YAML
values+=(-f "$chart/ci/kind-ussd-values.yaml" --set studio.enabled=false)
# One pod makes the keys. It cannot be ready, so nothing waits for it.
apply --set ussd.replicas=1
request=
for _ in $(seq 1 120); do
	request=$(k logs deployment/plux-ussd -c plux 2>/dev/null | sed -n 's/.*"enrolmentRequest":"\([^"]*\)".*/\1/p' | tail -n 1) || true
	[ -n "$request" ] && break
	sleep 2
done
[ -n "$request" ] || fail "the ussd role wrote no enrolment request"
printf '%s' "$request" >"$work/enrolment"
ready=$(k get deployment plux-ussd -o jsonpath='{.status.readyReplicas}')
[ "${ready:-0}" = 0 ] || fail "the ussd role is ready without an enrolment (USSD-031)"

seeded=$(k exec deploy/plux-worker -- /usr/local/bin/plux-server seed -config /etc/plux/plux.yaml -out -)
value() { printf '%s\n' "$seeded" | sed -n "s/^PLUX_DEV_$1=//p" | head -n 1; }
ORG=$(value ORGANIZATION)
APP=$(value APP)
[ -n "$ORG" ] && [ -n "$APP" ] || fail "seed did not print an organisation and an app"
k port-forward svc/plux-api 18080:8080 >/dev/null 2>&1 &
pids+=("$!")
curl -fsS --retry 30 --retry-all-errors --retry-delay 2 -o /dev/null http://127.0.0.1:18080/livez
# Only an installation administrator enrols a runtime, in a browser session with
# a fresh step-up (USSD-031, SEC-103); the server refuses every token. Nobody
# holds a security key here, so the test writes that session into its own
# database. The call itself runs for real.
session=plux_ses_$(openssl rand -hex 16)
csrf=$(openssl rand -hex 16)
primary=$(k get pod -l cnpg.io/cluster=plux-pg,cnpg.io/instanceRole=primary -o jsonpath='{.items[0].metadata.name}')
k exec -i "$primary" -c postgres -- psql -qAt -v ON_ERROR_STOP=1 -d plux >/dev/null <<SQL
with person as (
	update users set installation_admin = true
	where id = (select user_id from access_tokens where organization_id = '$ORG' and source = 'seed' limit 1)
	returning id)
insert into sessions (id, user_id, secret_hash, csrf_token, mfa_at, step_up_at, expires_at)
select gen_random_uuid(), id, sha256('$session'), '$csrf', now(), now(), now() + interval '10 minutes' from person;
SQL
enrol() { # headers...
	curl -sS -o "$work/runtime.json" -w '%{http_code}' -H 'Content-Type: application/json' -H "X-Plux-Organization: $ORG" "$@" \
		-d "{\"request\":\"$(cat "$work/enrolment")\",\"name\":\"cluster-test\",\"scopes\":[{\"orgId\":\"$ORG\",\"appId\":\"$APP\"}]}" \
		http://127.0.0.1:18080/plux.v1.ServerRuntimeService/EnrolServerRuntime
}
[ "$(enrol -H "Authorization: Bearer $(value TOKEN)")" = 403 ] || fail "a token enrolled a server runtime"
code=$(enrol -H "Cookie: __Host-plux_session=$session" -H "X-CSRF-Token: $csrf")
[ "$code" = 200 ] || fail "the enrolment answered $code: $(cat "$work/runtime.json")"
runtime=$(sed -n 's/.*"serverRuntime":{"id":"\([^"]*\)".*/\1/p' "$work/runtime.json")
[ -n "$runtime" ] || fail "the enrolment returned no identifier"
values+=(--set "ussd.runtimeID=$runtime")
install
test_chart

echo "── rolling upgrade"
# A new pod annotation rolls every role; the pre-upgrade hook migrates first.
install --set api.podAnnotations.e2e-roll=1 --set worker.podAnnotations.e2e-roll=1 --set ussd.podAnnotations.e2e-roll=1
test_chart

echo "── failover: Valkey master"
master=$("$KUBECTL" --namespace "$NAMESPACE" exec plux-valkey-1 -c sentinel -- sh -c \
	'valkey-cli --tls --cacert /tls/ca.crt -p 26379 sentinel get-master-addr-by-name plux | head -n 1')
echo "master: $master"
"$KUBECTL" --namespace "$NAMESPACE" delete pod "${master%%.*}" --wait=true
"$KUBECTL" --namespace "$NAMESPACE" rollout status statefulset/plux-valkey --timeout=300s
test_chart

echo "── failover: PostgreSQL primary"
"$KUBECTL" --namespace "$NAMESPACE" delete pod -l cnpg.io/cluster=plux-pg,cnpg.io/instanceRole=primary --wait=true
"$KUBECTL" --namespace "$NAMESPACE" wait --for=condition=Ready cluster/plux-pg --timeout=300s
test_chart

echo "✓ kind end-to-end: install, helm test, the ussd role enrolled, rolling upgrade and two failovers"
