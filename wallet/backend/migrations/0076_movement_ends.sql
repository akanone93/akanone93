-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What `identity` says has ended (IDN-054). The engine reads the stream of identity.WatchEnded
-- before it authorises a movement and writes what it names here; the database then refuses to
-- authorise a movement of which a confirmer has ended. A part that does not answer lets nothing
-- through: without a position, or with a confirmation from before the first one, the answer is
-- `unknown`. Times are those of the database, in milliseconds.

CREATE TABLE movement.ended (
    kind text NOT NULL CHECK (kind IN ('person', 'session', 'key')),
    subject text NOT NULL CHECK (subject ~ '^[A-Za-z0-9_-]{1,80}$'),
    ended_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (kind, subject, ended_ms)
);
SELECT kit.keep('movement.ended', 'history');

-- How far the stream has been read; `since_ms` is from when on nothing has been missed.
CREATE TABLE movement.watch (
    one boolean PRIMARY KEY DEFAULT true CHECK (one),
    position text NOT NULL CHECK (position ~ '^[A-Za-z0-9_-]{1,64}$'),
    since_ms bigint NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.watch', 'state');

-- The thumbprint of the phone key under which a quote was asked for.
CREATE TABLE movement.quote_key (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    phone_key text NOT NULL CHECK (phone_key ~ '^[0-9a-f]{64}$'),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.quote_key', 'history');

-- When each mandate was confirmed, by the clock of the database.
CREATE TABLE movement.mandate_seen (
    mandate_id uuid PRIMARY KEY REFERENCES movement.mandate (id),
    at_ms bigint NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.mandate_seen', 'history');

-- Who has confirmed a movement: the payer, and each person who approved it besides. An
-- execution of a mandate rests on the mandate, so only the person counts, from its confirmation
-- on; a session or a phone has nothing to do with it.
CREATE TABLE movement.confirmer (
    movement_id uuid NOT NULL REFERENCES movement.movement (id),
    party text NOT NULL,
    session_id uuid,
    phone_key text,
    at_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (movement_id, party)
);
SELECT kit.keep('movement.confirmer', 'history');

CREATE FUNCTION movement.db_ms() RETURNS bigint
LANGUAGE sql STABLE PARALLEL SAFE SET search_path = pg_catalog, pg_temp AS $$
    SELECT floor(extract(epoch FROM transaction_timestamp()) * 1000)::bigint;
$$;

CREATE FUNCTION movement.note_confirmer() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    confirmed bigint;
BEGIN
    SELECT s.at_ms INTO confirmed FROM movement.quote_mandate AS l
        JOIN movement.mandate_seen AS s ON s.mandate_id = l.mandate_id
        WHERE l.quote_id = NEW.quote_id;
    IF FOUND THEN
        INSERT INTO movement.confirmer (movement_id, party, at_ms)
        VALUES (NEW.id, NEW.party, confirmed);
    ELSE
        INSERT INTO movement.confirmer (movement_id, party, session_id, phone_key, at_ms)
        SELECT NEW.id, NEW.party, q.session_id, k.phone_key, movement.db_ms()
            FROM movement.quote AS q LEFT JOIN movement.quote_key AS k ON k.quote_id = q.id
            WHERE q.id = NEW.quote_id;
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER a_confirmer AFTER INSERT ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.note_confirmer();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER a_confirmer;

CREATE FUNCTION movement.note_mandate_seen() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO movement.mandate_seen (mandate_id, at_ms) VALUES (NEW.id, movement.db_ms());
    RETURN NULL;
END;
$$;
CREATE TRIGGER b_seen AFTER INSERT ON movement.mandate
    FOR EACH ROW EXECUTE FUNCTION movement.note_mandate_seen();
ALTER TABLE movement.mandate ENABLE ALWAYS TRIGGER b_seen;

-- Why a movement must not be authorised: `unknown` while nothing can be said, then `person`,
-- `session` or `key`; NULL if nothing speaks against it.
CREATE FUNCTION movement.ended_of(p_movement uuid) RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE
        WHEN NOT EXISTS (SELECT FROM movement.watch)
            OR NOT EXISTS (SELECT FROM movement.confirmer AS c WHERE c.movement_id = p_movement)
            OR EXISTS (SELECT FROM movement.confirmer AS c, movement.watch AS w
                WHERE c.movement_id = p_movement AND c.at_ms < w.since_ms)
            THEN 'unknown'
        WHEN EXISTS (SELECT FROM movement.confirmer AS c JOIN movement.ended AS e
                ON e.kind = 'person' AND e.subject = c.party AND e.ended_ms >= c.at_ms
                WHERE c.movement_id = p_movement) THEN 'person'
        WHEN EXISTS (SELECT FROM movement.confirmer AS c JOIN movement.ended AS e
                ON e.kind = 'session' AND e.subject = c.session_id::text
                WHERE c.movement_id = p_movement) THEN 'session'
        WHEN EXISTS (SELECT FROM movement.confirmer AS c JOIN movement.ended AS e
                ON e.kind = 'key' AND e.subject = c.phone_key
                WHERE c.movement_id = p_movement) THEN 'key'
    END;
$$;

CREATE FUNCTION movement.guard_ended() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'authorised' AND OLD.state <> 'authorised'
        AND movement.ended_of(NEW.id) IS NOT NULL
    THEN
        RAISE EXCEPTION 'a confirmer has ended, or it is not known' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER e_ended BEFORE UPDATE ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_ended();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER e_ended;

-- One page of the stream. A key and a party stand in p_subjects, a session in p_sessions. The
-- position moves only from the one that was read, so two readers cannot skip an entry.
CREATE FUNCTION movement.note_ends(
    p_after text, p_position text, p_kinds text[], p_subjects text[], p_sessions uuid[],
    p_ms bigint[])
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO movement.ended (kind, subject, ended_ms)
        SELECT u.kind, coalesce(u.session::text, u.subject), u.ms
        FROM unnest(p_kinds, p_subjects, p_sessions, p_ms) AS u(kind, subject, session, ms)
        ON CONFLICT DO NOTHING;
    INSERT INTO movement.watch (position, since_ms)
        SELECT p_position, movement.db_ms() WHERE p_after IS NULL
        ON CONFLICT DO NOTHING;
    UPDATE movement.watch SET position = p_position
        WHERE position = p_after AND position <> p_position;
$$;

CREATE FUNCTION movement.note_key(p_quote uuid, p_key text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO movement.quote_key (quote_id, phone_key) VALUES (p_quote, p_key);
$$;

REVOKE INSERT, UPDATE, DELETE ON movement.ended, movement.watch, movement.quote_key,
    movement.mandate_seen, movement.confirmer FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    movement.db_ms(), movement.ended_of(uuid),
    movement.note_ends(text, text, text[], text[], uuid[], bigint[]),
    movement.note_key(uuid, text)
    TO movement_write;
GRANT EXECUTE ON FUNCTION movement.ended_of(uuid) TO movement_read;
