# Keeping USSD data inside a country

This page says how to keep USSD sessions, user data, telemetry and backups inside one country, with
Ethiopia as the worked example (`DEP-065`). Plux does not decide what your law requires: ask your
legal adviser. Running the role is in [Running USSD](ussd.md).

**Plux does not move data and does not check where a server stands.** Data stays in the country
because every component that holds it is deployed there. Check each place below.

## Sessions

Live sessions are in Valkey only, and there is no memory fallback. Run Valkey in the country, with
its replicas and Sentinels (`valkey.mode`, `valkey.external` or the chart's own). The `ussd` role
and the `api` and function-runner roles that serve it run there too, so no session is handled
outside.

## User data

| Where | What to place in the country | Chart values |
|---|---|---|
| PostgreSQL | Primary and replicas | `postgresql.mode`, `postgresql.cnpg.*` or `postgresql.external` |
| Object storage | Bundles and files | `objectStorage.mode`, `objectStorage.region`, `objectStorage.external` |
| Key backend | Vault or the hardware security module | `signing.backend`, `signing.vault.address` |
| Delegates | Your authentication delegate and, if you use one, your storage delegate | Reached through `networkPolicy.extraEgress.ussd` |
| Operators | Their connections; declare each one's `region` | `ussd.smpp` |

## Telemetry

Analytics events are stored by the server, in PostgreSQL or, after a
[switch-over](../runbooks/clickhouse-switch-over.md), in ClickHouse: keep that store in the country.
Logs, metrics and traces stay in the country when their collectors do. Set `server.otlpEndpoint` to
a collector in the country, and send pod logs and Prometheus data to stores there. Phone numbers,
PINs and sensitive values are not written to them, but session records are still data about your
users.

## Backups

Backups include user data, so they follow the same rule.

- `postgresql.cnpg.backup.endpoint` and `postgresql.cnpg.backup.region` name the store that takes
  the WAL archive and the base backups. Leave the endpoint empty only if the chart's own store
  runs in the country.
- Copies, snapshots and disaster-recovery sites count too. A replica of the bucket or a second site
  abroad breaks residency.
- A restore target is in the country. See [backup and restore](../runbooks/backup-and-restore.md).

## Ethiopia, worked example

1. Place the cluster, PostgreSQL, Valkey, object storage, the key backend, the telemetry stores and
   the backup store in Ethiopia.
2. Set the region. The chart passes it to the `ussd` and `api` roles:

   ```yaml
   ussd:
     enabled: true
     dataResidencyRegion: ET
     smpp:
       - {cidr: 196.188.0.10/32, port: 2775}  # your operator's address, not this one
   server:
     otlpEndpoint: otel-collector.observability.svc:4317  # a collector in Ethiopia
   postgresql:
     cnpg:
       backup:
         enabled: true
         endpoint: https://s3.example.et  # a store in Ethiopia
   ```

3. Give each operator connection the region `ET`. Studio and the API warn about a connection
   declared outside it. A warning is not a block.
4. Keep the evidence: where each component and backup runs, and who can reach it from outside.
