-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- The database role of the ussd server role (DEP-063, L-8). The process that
-- answers the phone networks connects as plux_ussd and holds only the rights
-- below, so that taking it over gives nobody the rest of the database.
--
-- plux_ussd_grants() gives the role all its rights and can be called again at
-- any time. A later migration that gives the role a table puts its part in a
-- function of its own, named plux_ussd_grants_<table>, and calls
-- plux_ussd_grants(), which runs every part.
--
-- A role belongs to the whole PostgreSQL server and creating one needs
-- CREATEROLE, which the user of the api role usually does not have. An
-- administrator then runs, in this order:
--     CREATE ROLE plux_ussd LOGIN PASSWORD '...';   -- as an administrator
--     SELECT plux_ussd_grants();                    -- as the tables' owner
-- A role this migration creates cannot sign in until an administrator gives
-- it a password: ALTER ROLE plux_ussd LOGIN PASSWORD '...'.
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'plux_ussd') THEN
        CREATE ROLE plux_ussd NOLOGIN;
    END IF;
EXCEPTION
    WHEN duplicate_object OR unique_violation THEN
        -- The migration of another database of the server was faster.
        NULL;
    WHEN insufficient_privilege THEN
        RAISE NOTICE 'the ussd role needs a database role: run CREATE ROLE plux_ussd NOLOGIN as an administrator, then SELECT plux_ussd_grants() as the owner of the tables';
END;
$$;

CREATE FUNCTION plux_ussd_grants() RETURNS void
    LANGUAGE plpgsql
    AS $$
    DECLARE
        part name;
    BEGIN
        IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'plux_ussd') THEN
            RAISE NOTICE 'the database role plux_ussd does not exist; nothing was granted';
            RETURN;
        END IF;
        EXECUTE format('GRANT USAGE ON SCHEMA %I TO plux_ussd', current_schema());

        -- What a dial opens, and the settings of the app it opens.
        GRANT SELECT ON short_codes, short_code_proofs, short_code_route_sets, short_code_routes, ussd_settings TO plux_ussd;
        -- The app's name, and whether it is in the trash.
        GRANT SELECT (id, name, deleted_at) ON apps TO plux_ussd;

        -- A dial that proves a code.
        GRANT UPDATE (state, proof, proof_reference, proven_at) ON short_codes TO plux_ussd;
        GRANT UPDATE (attempts), DELETE ON short_code_proofs TO plux_ussd;

        -- Appending to the audit log. Extending the chain reads the place and
        -- the hash of the entry before the new one, and nothing of what it
        -- says. The policy of the table keeps it to the organisation of the
        -- transaction.
        GRANT INSERT ON audit_log TO plux_ussd;
        GRANT SELECT (organization_id, sequence, entry_hash) ON audit_log TO plux_ussd;

        -- What the row-level policies of these tables call.
        -- plux_app_restricted() looks for restrictions of a signed-in person,
        -- so the role may name these columns; the policies below show it no
        -- row of either table.
        GRANT EXECUTE ON FUNCTION plux_in_scope(text), plux_current_organization(), plux_current_user(), plux_app_restricted(uuid) TO plux_ussd;
        GRANT SELECT (organization_id, patterns, environment, app_id, subject_kind, user_id, team_id) ON restriction_policies TO plux_ussd;
        GRANT SELECT (organization_id, user_id, team_id) ON memberships TO plux_ussd;

        FOR part IN
            SELECT proname FROM pg_proc
             WHERE pronamespace = current_schema()::regnamespace AND starts_with(proname, 'plux_ussd_grants_')
             ORDER BY proname
        LOOP
            EXECUTE format('SELECT %I()', part);
        END LOOP;
    END;
    $$;

COMMENT ON FUNCTION plux_ussd_grants() IS
    'Grants the database role plux_ussd everything the ussd server role needs, and nothing else (DEP-063).';

SELECT plux_ussd_grants();

-- The tenant policies trust the organisation a transaction names, which the
-- role could choose freely. These bind it whatever it names, and change
-- nothing for any other user: it sees no person's membership or restriction,
-- and it can prove a code but never approve one (USSD-012).
CREATE POLICY plux_ussd_none ON memberships AS RESTRICTIVE FOR SELECT USING (current_user <> 'plux_ussd');
CREATE POLICY plux_ussd_none ON restriction_policies AS RESTRICTIVE FOR SELECT USING (current_user <> 'plux_ussd');
CREATE POLICY plux_ussd_prove_only ON short_codes AS RESTRICTIVE FOR UPDATE
    USING (current_user <> 'plux_ussd' OR state = 'unproven')
    WITH CHECK (current_user <> 'plux_ussd' OR (state = 'proven' AND proof = 'dial'));
