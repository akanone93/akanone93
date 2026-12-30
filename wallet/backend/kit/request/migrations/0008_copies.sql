-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What a part keeps to check the passes of persons itself (ARC-087, IDN-054, IDN-051): the keys
-- that sign tokens, and what has ended. No part keeps the keys of persons: the pass shows its
-- key and the signed token names the thumbprint. Each list of an owner has a number that rises
-- without gaps. Only the function below writes, so that no role can set back a number, revive
-- an ended key of tokens or remove an end. An end is kept for 10 minutes after it was last
-- told, which is longer than any token lives.

CREATE FUNCTION kit.never_back() RETURNS trigger LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'a number never goes back' USING ERRCODE = 'check_violation';
END $$;

CREATE FUNCTION kit.equip_copies(module text) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    EXECUTE format($sql$
        CREATE TABLE %1$I.kit_copy_list (
            owner text PRIMARY KEY CHECK (owner IN ('identity', 'staff')),
            n bigint NOT NULL CHECK (n > 0),
            as_of timestamptz NOT NULL,
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_copy_list IS 'The last list taken from each owner.';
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
        CREATE TABLE %1$I.kit_copy_ended (
            session uuid PRIMARY KEY,
            seen timestamptz NOT NULL DEFAULT statement_timestamp(),
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_copy_ended IS 'Sessions that have ended.';
        CREATE INDEX kit_copy_ended_seen ON %1$I.kit_copy_ended (seen);
        CREATE TABLE %1$I.kit_copy_thumbprints (
            thumbprint bytea PRIMARY KEY CHECK (octet_length(thumbprint) = 32),
            seen timestamptz NOT NULL DEFAULT statement_timestamp(),
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_copy_thumbprints IS 'Keys of persons that have ended.';
        CREATE INDEX kit_copy_thumbprints_seen ON %1$I.kit_copy_thumbprints (seen);
        CREATE TABLE %1$I.kit_copy_persons (
            party uuid PRIMARY KEY,
            blocked boolean NOT NULL,
            seen timestamptz NOT NULL DEFAULT statement_timestamp(),
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_copy_persons IS 'Persons whom identity has ended.';
        CREATE INDEX kit_copy_persons_seen ON %1$I.kit_copy_persons (seen);
        -- Stop orders of the watch as this part took them (PRF-010, SAF-033). A kept order is
        -- never changed or removed, and the named number never goes back.
        CREATE TABLE %1$I.kit_orders (
            n bigint PRIMARY KEY CHECK (n > 0),
            statement text NOT NULL CHECK (length(statement) BETWEEN 1 AND 8000),
            taken_ms bigint NOT NULL CHECK (taken_ms >= 0),
            lift_of bigint CHECK (lift_of > 0 AND lift_of < n),
            first_signer text,
            first_signature bytea,
            second_signer text,
            second_signature bytea,
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_orders IS 'Stop orders of the watch.';
        CREATE TABLE %1$I.kit_heard (
            one boolean PRIMARY KEY CHECK (one),
            named bigint NOT NULL CHECK (named >= 0),
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_heard IS 'The last number that the watch has named.';
        SELECT kit.keep('%1$I.kit_orders', 'state');
        SELECT kit.keep('%1$I.kit_heard', 'state');
        REVOKE UPDATE, DELETE ON %1$I.kit_orders FROM %2$I;
        REVOKE DELETE ON %1$I.kit_heard FROM %2$I;
        CREATE TRIGGER kit_heard_rises BEFORE UPDATE ON %1$I.kit_heard
            FOR EACH ROW WHEN (NEW.named < OLD.named) EXECUTE FUNCTION kit.never_back();
        -- The keys and rights of staff as this part has checked them itself (STF-020,
        -- proofs.md §4). An ended entry never returns, a right only narrows, no number goes
        -- back, and nothing is removed.
        CREATE TABLE %1$I.kit_staff_key (
            credential bytea PRIMARY KEY CHECK (octet_length(credential) BETWEEN 1 AND 1023),
            person uuid NOT NULL,
            public bytea NOT NULL CHECK (octet_length(public) = 65),
            first_day date NOT NULL,
            last_day date NOT NULL,
            ended boolean NOT NULL DEFAULT false,
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_staff_key IS 'Security keys of staff.';
        CREATE TABLE %1$I.kit_staff_right (
            assignment uuid PRIMARY KEY,
            person uuid NOT NULL,
            rights text[] NOT NULL,
            from_day date NOT NULL,
            until_day date NOT NULL,
            scoped boolean NOT NULL,
            ended boolean NOT NULL DEFAULT false,
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_staff_right IS 'Assignments of staff that passed.';
        CREATE TABLE %1$I.kit_staff_state (
            one boolean PRIMARY KEY CHECK (one),
            version bigint NOT NULL CHECK (version >= 0),
            ceremony_n bigint NOT NULL CHECK (ceremony_n >= 0),
            ceremony_hash bytea CHECK (octet_length(ceremony_hash) = 32),
            as_of_ms bigint NOT NULL CHECK (as_of_ms >= 0),
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_staff_state IS 'How far the lists of staff were taken.';
        SELECT kit.keep('%1$I.kit_staff_key', 'state');
        SELECT kit.keep('%1$I.kit_staff_right', 'state');
        SELECT kit.keep('%1$I.kit_staff_state', 'state');
        REVOKE DELETE ON %1$I.kit_staff_key, %1$I.kit_staff_right, %1$I.kit_staff_state
            FROM %2$I;
        CREATE TRIGGER kit_staff_key_narrows BEFORE UPDATE ON %1$I.kit_staff_key
            FOR EACH ROW WHEN ((OLD.ended AND NOT NEW.ended) OR NEW.person <> OLD.person
                OR NEW.public <> OLD.public OR NEW.first_day <> OLD.first_day
                OR NEW.last_day <> OLD.last_day)
            EXECUTE FUNCTION kit.never_back();
        CREATE TRIGGER kit_staff_right_narrows BEFORE UPDATE ON %1$I.kit_staff_right
            FOR EACH ROW WHEN ((OLD.ended AND NOT NEW.ended) OR NEW.person <> OLD.person
                OR NOT NEW.rights <@ OLD.rights OR NEW.from_day <> OLD.from_day
                OR NEW.until_day <> OLD.until_day OR (OLD.scoped AND NOT NEW.scoped))
            EXECUTE FUNCTION kit.never_back();
        CREATE TRIGGER kit_staff_state_rises BEFORE UPDATE ON %1$I.kit_staff_state
            FOR EACH ROW WHEN (NEW.version < OLD.version OR NEW.ceremony_n < OLD.ceremony_n)
            EXECUTE FUNCTION kit.never_back();
        SELECT kit.keep('%1$I.kit_copy_list', 'state');
        SELECT kit.keep('%1$I.kit_copy_tokens', 'state');
        SELECT kit.keep('%1$I.kit_copy_ended', 'passing');
        SELECT kit.keep('%1$I.kit_copy_thumbprints', 'passing');
        SELECT kit.keep('%1$I.kit_copy_persons', 'passing');
        REVOKE INSERT, UPDATE ON %1$I.kit_copy_list, %1$I.kit_copy_tokens FROM %2$I;
        REVOKE INSERT, UPDATE, DELETE ON %1$I.kit_copy_ended, %1$I.kit_copy_thumbprints,
            %1$I.kit_copy_persons FROM %2$I;

        CREATE FUNCTION %1$I.kit_take_list(of_owner text, number bigint,
            complete timestamptz, items jsonb) RETURNS boolean
        LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $f$
        DECLARE
            item jsonb;
            past timestamptz := statement_timestamp() - interval '10 minutes';
        BEGIN
            IF complete > statement_timestamp() + interval '1 second' THEN
                RETURN false;
            END IF;
            -- The next number only. Lists older than any end can matter may be gone at the
            -- owner: a part that was away goes on from one that is that old itself, so that
            -- all it passes over are older still.
            UPDATE %1$I.kit_copy_list SET n = number, as_of = complete
            WHERE owner = of_owner AND as_of <= complete
                AND (n = number - 1 OR (n < number AND complete < past));
            IF NOT FOUND THEN
                INSERT INTO %1$I.kit_copy_list (owner, n, as_of)
                SELECT of_owner, number, complete WHERE number = 1 OR complete < past
                ON CONFLICT (owner) DO NOTHING;
                IF NOT FOUND THEN
                    RETURN false;
                END IF;
            END IF;
            DELETE FROM %1$I.kit_copy_ended WHERE seen < past;
            DELETE FROM %1$I.kit_copy_thumbprints WHERE seen < past;
            DELETE FROM %1$I.kit_copy_persons WHERE seen < past;
            FOR item IN SELECT * FROM jsonb_array_elements(items) LOOP
                CASE item->>'kind'
                WHEN 'session' THEN
                    INSERT INTO %1$I.kit_copy_ended (session)
                    VALUES ((item->>'id')::uuid)
                    ON CONFLICT (session) DO UPDATE SET seen = statement_timestamp();
                WHEN 'thumbprint' THEN
                    INSERT INTO %1$I.kit_copy_thumbprints (thumbprint)
                    VALUES (decode(item->>'id', 'hex'))
                    ON CONFLICT (thumbprint) DO UPDATE SET seen = statement_timestamp();
                WHEN 'person', 'person_back' THEN
                    IF of_owner <> 'identity' THEN
                        RAISE 'only identity ends persons';
                    END IF;
                    INSERT INTO %1$I.kit_copy_persons (party, blocked)
                    VALUES ((item->>'id')::uuid, item->>'kind' = 'person')
                    ON CONFLICT (party) DO UPDATE
                    SET blocked = excluded.blocked, seen = statement_timestamp();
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

SELECT kit.equip_copies(name) FROM kit.modules;
