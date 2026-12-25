-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The copies of a part by owner: each list has a number that rises without gaps (ARC-087,
-- IDN-054, IDN-051). Only the function below writes, so that no role can set back a number,
-- revive an ended key or remove an end.

CREATE FUNCTION kit.equip_lists(module text) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    EXECUTE format($sql$
        DROP TABLE %1$I.kit_copy_state, %1$I.kit_copy_keys;
        CREATE TABLE %1$I.kit_copy_list (
            owner text PRIMARY KEY CHECK (owner IN ('identity', 'staff')),
            n bigint NOT NULL CHECK (n > 0),
            as_of timestamptz NOT NULL,
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_copy_list IS 'The last list taken from each owner.';
        CREATE TABLE %1$I.kit_copy_keys (
            thumbprint bytea PRIMARY KEY CHECK (octet_length(thumbprint) = 32),
            owner text NOT NULL CHECK (owner IN ('identity', 'staff')),
            public bytea CHECK (octet_length(public) = 65),
            ended boolean NOT NULL DEFAULT false,
            cause_id uuid NOT NULL,
            CHECK (ended OR public IS NOT NULL)
        );
        COMMENT ON TABLE %1$I.kit_copy_keys IS 'Keys that sign passes.';
        CREATE TABLE %1$I.kit_copy_tokens (
            owner text NOT NULL CHECK (owner IN ('identity', 'staff')),
            name text NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
            public bytea CHECK (octet_length(public) = 65),
            ended boolean NOT NULL DEFAULT false,
            cause_id uuid NOT NULL,
            PRIMARY KEY (owner, name),
            CHECK (ended OR public IS NOT NULL)
        );
        COMMENT ON TABLE %1$I.kit_copy_tokens IS 'Keys that sign session tokens.';
        CREATE TABLE %1$I.kit_copy_persons (
            party uuid PRIMARY KEY,
            blocked boolean NOT NULL,
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_copy_persons IS 'Persons whom identity has ended.';
        SELECT kit.keep('%1$I.kit_copy_list', 'state');
        SELECT kit.keep('%1$I.kit_copy_keys', 'state');
        SELECT kit.keep('%1$I.kit_copy_tokens', 'state');
        SELECT kit.keep('%1$I.kit_copy_persons', 'state');
        REVOKE INSERT, UPDATE ON %1$I.kit_copy_list, %1$I.kit_copy_keys,
            %1$I.kit_copy_tokens, %1$I.kit_copy_persons FROM %2$I;

        CREATE FUNCTION %1$I.kit_take_list(of_owner text, number bigint,
            complete timestamptz, items jsonb) RETURNS boolean
        LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $f$
        DECLARE
            item jsonb;
        BEGIN
            IF complete > statement_timestamp() + interval '1 second' THEN
                RETURN false;
            END IF;
            IF number = 1 THEN
                INSERT INTO %1$I.kit_copy_list (owner, n, as_of)
                VALUES (of_owner, 1, complete) ON CONFLICT (owner) DO NOTHING;
            ELSE
                UPDATE %1$I.kit_copy_list SET n = number, as_of = complete
                WHERE owner = of_owner AND n = number - 1 AND as_of <= complete;
            END IF;
            IF NOT FOUND THEN
                RETURN false;
            END IF;
            FOR item IN SELECT * FROM jsonb_array_elements(items) LOOP
                CASE item->>'kind'
                WHEN 'session' THEN
                    INSERT INTO %1$I.kit_copy_ended (session)
                    VALUES ((item->>'id')::uuid) ON CONFLICT DO NOTHING;
                WHEN 'person', 'person_back' THEN
                    IF of_owner <> 'identity' THEN
                        RAISE 'only identity ends persons';
                    END IF;
                    INSERT INTO %1$I.kit_copy_persons AS p (party, blocked)
                    VALUES ((item->>'id')::uuid, item->>'kind' = 'person')
                    ON CONFLICT (party) DO UPDATE
                    SET blocked = excluded.blocked;
                WHEN 'key', 'key_end' THEN
                    INSERT INTO %1$I.kit_copy_keys AS k (thumbprint, owner, public, ended)
                    VALUES (decode(item->>'id', 'hex'), of_owner,
                        decode(item->>'public', 'hex'), item->>'kind' = 'key_end')
                    ON CONFLICT (thumbprint) DO UPDATE SET ended = true
                    WHERE excluded.ended AND k.owner = excluded.owner;
                WHEN 'token', 'token_end' THEN
                    INSERT INTO %1$I.kit_copy_tokens AS t (owner, name, public, ended)
                    VALUES (of_owner, item->>'id', decode(item->>'public', 'hex'),
                        item->>'kind' = 'token_end')
                    ON CONFLICT (owner, name) DO UPDATE SET ended = true
                    WHERE excluded.ended;
                ELSE
                    RAISE 'unknown entry of a list';
                END CASE;
            END LOOP;
            RETURN true;
        END;
        $f$;
        REVOKE ALL ON FUNCTION %1$I.kit_take_list(text, bigint, timestamptz, jsonb)
            FROM PUBLIC;
        GRANT EXECUTE ON FUNCTION %1$I.kit_take_list(text, bigint, timestamptz, jsonb)
            TO %2$I;
    $sql$, module, module || '_write');
END;
$$;

SELECT kit.equip_lists(name) FROM kit.modules;
