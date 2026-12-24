-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What a migration must not leave behind. An empty answer means that every table refuses changes
-- without a cause and that every role has at most the rights of its module.
WITH own_schemas AS (
    SELECT n.oid, n.nspname AS name, n.nspowner, n.nspacl
    FROM pg_namespace AS n
    WHERE n.nspname !~ '^pg_' AND n.nspname <> 'information_schema'
), own_roles AS (
    SELECT r.oid, r.rolname AS name FROM pg_roles AS r
    WHERE r.rolname IN ('wallet_owner', 'wallet_cause')
), relations AS (
    SELECT c.oid, s.name AS module, s.name || '.' || c.relname AS name, c.relkind, c.relispartition,
        c.relowner, c.relacl, c.reloptions, (
            SELECT t.tgtype FROM pg_trigger AS t
            WHERE t.tgrelid = c.oid AND t.tgname = 'kit_refused' AND t.tgenabled = 'A'
                AND t.tgfoid = 'kit.refuse_statement'::regproc
        ) AS refused, (
            SELECT count(*) FROM pg_trigger AS t
            WHERE t.tgrelid = c.oid AND t.tgenabled = 'A' AND (
                (t.tgname = 'kit_z_cause' AND t.tgfoid = 'kit.check_cause'::regproc)
                OR (t.tgname IN ('kit_added', 'kit_changed', 'kit_removed')
                    AND t.tgfoid = 'kit.count_rows'::regproc))
        ) AS counted
    FROM pg_class AS c JOIN own_schemas AS s ON s.oid = c.relnamespace
), rights AS (
    SELECT r.name AS object, r.module, r.relkind, r.refused, r.relispartition, a.grantee,
        a.privilege_type AS privilege
    FROM relations AS r CROSS JOIN LATERAL aclexplode(r.relacl) AS a
    WHERE a.grantee <> r.relowner
), named_rights AS (
    SELECT r.*, coalesce(g.rolname, 'PUBLIC') AS role
    FROM rights AS r LEFT JOIN pg_roles AS g ON g.oid = r.grantee
), findings AS (
    SELECT 'not kept: ' || r.name AS finding FROM relations AS r
    WHERE r.relkind IN ('r', 'p') AND NOT r.relispartition
        AND r.name NOT IN ('kit.causes', 'kit.changes')
        AND (r.refused IS NULL OR r.counted <> 4)
    UNION ALL
    SELECT 'may be changed: ' || r.name FROM relations AS r
    WHERE r.name IN ('kit.causes', 'kit.changes') AND (r.refused IS NULL OR r.refused & 56 <> 56)
    UNION ALL
    SELECT 'no cause_id: ' || r.name FROM relations AS r
    WHERE r.relkind IN ('r', 'p') AND r.name NOT IN ('kit.causes', 'kit.changes')
        AND NOT EXISTS (
            SELECT FROM pg_attribute AS a WHERE a.attrelid = r.oid AND a.attname = 'cause_id'
                AND a.atttypid = 'uuid'::regtype AND a.attnotnull)
    UNION ALL
    SELECT 'kind not allowed: ' || r.name FROM relations AS r
    WHERE r.relkind NOT IN ('r', 'p', 'i', 'I', 'S', 'v', 'c')
    UNION ALL
    SELECT 'view with foreign rights: ' || r.name FROM relations AS r
    WHERE r.relkind = 'v' AND NOT coalesce(r.reloptions @> ARRAY['security_invoker=true'], false)
    UNION ALL
    SELECT 'owner: ' || r.name FROM relations AS r
    WHERE r.relowner NOT IN (SELECT oid FROM own_roles WHERE name = 'wallet_owner')
    UNION ALL
    SELECT 'owner: ' || s.name FROM own_schemas AS s
    WHERE s.nspowner NOT IN (SELECT oid FROM own_roles WHERE name = 'wallet_owner')
    UNION ALL
    SELECT 'not a module: ' || s.name FROM own_schemas AS s
    WHERE s.name <> 'kit' AND s.name NOT IN (SELECT m.name FROM kit.modules AS m)
    UNION ALL
    SELECT format('right: %s on %s for %s', r.privilege, r.object, r.role) FROM named_rights AS r
    WHERE NOT (
        (r.module = 'kit' AND r.role = 'wallet_cause' AND r.privilege IN ('SELECT', 'INSERT')
            AND r.object IN ('kit.causes', 'kit.changes'))
        OR (r.object = 'kit.sealed_proofs' AND r.role = 'wallet_cause' AND r.privilege = 'INSERT')
        OR (r.module <> 'kit' AND NOT r.relispartition AND r.privilege = 'SELECT'
            AND r.role IN (r.module || '_read', r.module || '_write'))
        OR (r.module <> 'kit' AND r.relkind IN ('r', 'p') AND NOT r.relispartition
            AND r.role = r.module || '_write' AND (
                r.privilege = 'INSERT'
                OR (r.privilege = 'UPDATE' AND r.refused & 16 = 0)
                OR (r.privilege = 'DELETE' AND r.refused & 8 = 0))))
    UNION ALL
    SELECT format('right on a column: %s', r.name) FROM relations AS r
    JOIN pg_attribute AS a ON a.attrelid = r.oid WHERE a.attacl IS NOT NULL
    UNION ALL
    SELECT format('right: %s on schema %s for %s', a.privilege_type, s.name,
        coalesce(g.rolname, 'PUBLIC'))
    FROM own_schemas AS s CROSS JOIN LATERAL aclexplode(s.nspacl) AS a
    LEFT JOIN pg_roles AS g ON g.oid = a.grantee
    WHERE a.grantee <> s.nspowner AND NOT coalesce(a.privilege_type = 'USAGE' AND (
        (s.name = 'kit' AND g.rolname IN ('wallet_cause', 'wallet_part'))
        OR (s.name <> 'kit' AND g.rolname IN (s.name || '_read', s.name || '_write'))), false)
    UNION ALL
    SELECT format('right on function %s for %s', p.oid::regprocedure,
        coalesce(g.rolname, 'PUBLIC'))
    FROM pg_proc AS p JOIN own_schemas AS s ON s.oid = p.pronamespace
    CROSS JOIN LATERAL aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) AS a
    LEFT JOIN pg_roles AS g ON g.oid = a.grantee
    WHERE a.grantee <> p.proowner AND NOT coalesce(
        (s.name = 'kit' AND p.proname IN ('open_cause', 'seal_proof') AND g.rolname = 'wallet_part')
        OR (s.name <> 'kit' AND g.rolname IN (s.name || '_read', s.name || '_write')), false)
    UNION ALL
    SELECT format('function with foreign rights: %s', p.oid::regprocedure)
    FROM pg_proc AS p JOIN own_schemas AS s ON s.oid = p.pronamespace
    WHERE p.proowner NOT IN (SELECT oid FROM own_roles)
        OR (p.prosecdef AND NOT coalesce(p.proconfig @> ARRAY['search_path=pg_catalog, pg_temp'],
            false))
    UNION ALL
    SELECT 'power of a role: ' || r.rolname FROM pg_roles AS r
    WHERE (r.rolname IN ('wallet_part', 'wallet_cause')
            OR r.rolname IN (SELECT m.name || k.kind FROM kit.modules AS m
                CROSS JOIN (VALUES ('_read'), ('_write')) AS k (kind))
            OR EXISTS (
                SELECT FROM pg_auth_members AS am JOIN pg_roles AS p ON p.oid = am.roleid
                WHERE am.member = r.oid AND p.rolname = 'wallet_part' AND r.rolname <> 'wallet_owner'))
        AND (r.rolsuper OR r.rolcreaterole OR r.rolcreatedb OR r.rolreplication OR r.rolbypassrls)
)
SELECT f.finding FROM findings AS f ORDER BY f.finding LIMIT 20
