-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Own protections and trusted persons (TRS-030 to TRS-037). A looser choice acts only after its
-- time; 4 hours is the least that trust.loosenWait may be.

-- What a person confirmed for a looser choice, handed on to risk unchanged.
CREATE TABLE trust.proof_given (
    cause_id uuid NOT NULL,
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    party_id uuid NOT NULL,
    kind text NOT NULL CHECK (kind IN ('first_payment', 'trusted_person')),
    approval_id uuid NOT NULL UNIQUE,
    content text NOT NULL,
    request text NOT NULL,
    device_id uuid,
    session_id uuid NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp());
CREATE INDEX proof_given_party ON trust.proof_given (party_id, kind, id);
SELECT kit.keep('trust.proof_given', 'history');

CREATE TABLE trust.choice (
    cause_id uuid NOT NULL,
    party_id uuid PRIMARY KEY,
    first_payment text NOT NULL DEFAULT 'at_once'
        CHECK (first_payment IN ('at_once', 'wait', 'off')),
    wait_seconds bigint NOT NULL DEFAULT 0 CHECK (wait_seconds BETWEEN 0 AND 259200),
    pending_first text CHECK (pending_first IN ('at_once', 'wait', 'off')),
    pending_wait bigint CHECK (pending_wait BETWEEN 0 AND 259200),
    pending_from timestamptz,
    pending_proof bigint REFERENCES trust.proof_given,
    -- What risk still has to learn.
    send_no bigint NOT NULL DEFAULT 0,
    sent_no bigint NOT NULL DEFAULT 0,
    send_tries integer NOT NULL DEFAULT 0,
    send_next_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    CHECK ((first_payment = 'wait') = (wait_seconds > 0)),
    CHECK ((pending_from IS NULL) = (pending_first IS NULL)),
    CHECK ((pending_from IS NULL) = (pending_wait IS NULL)),
    CHECK ((pending_from IS NULL) = (pending_proof IS NULL)));
CREATE INDEX choice_unsent ON trust.choice (send_tries, send_next_at) WHERE send_no > sent_no;
CREATE INDEX choice_pending ON trust.choice (pending_from) WHERE pending_from IS NOT NULL;
SELECT kit.keep('trust.choice', 'state');

CREATE FUNCTION trust.strictness(p_first text, p_wait bigint) RETURNS bigint
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE p_first WHEN 'off' THEN 1000000000 WHEN 'wait' THEN p_wait ELSE 0 END;
$$;
GRANT EXECUTE ON FUNCTION trust.strictness(text, bigint) TO trust_write;

CREATE FUNCTION trust.guard_choice() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.first_payment <> 'at_once' OR NEW.pending_from IS NOT NULL THEN
            RAISE EXCEPTION 'a choice begins at once' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.party_id <> OLD.party_id THEN
        RAISE EXCEPTION 'whose a choice is stays' USING ERRCODE = 'WC003';
    END IF;
    IF trust.strictness(NEW.first_payment, NEW.wait_seconds)
        < trust.strictness(OLD.first_payment, OLD.wait_seconds)
        AND (OLD.pending_from IS NULL OR OLD.pending_from > transaction_timestamp()
            OR NEW.pending_from IS NOT NULL
            OR (NEW.first_payment, NEW.wait_seconds)
                IS DISTINCT FROM (OLD.pending_first, OLD.pending_wait)) THEN
        RAISE EXCEPTION 'a looser choice acts after its time' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.pending_from IS NOT NULL
        AND (NEW.pending_from, NEW.pending_first, NEW.pending_wait, NEW.pending_proof)
            IS DISTINCT FROM
            (OLD.pending_from, OLD.pending_first, OLD.pending_wait, OLD.pending_proof)
        AND (NEW.pending_from < transaction_timestamp() + interval '4 hours'
            OR NEW.pending_proof IS NOT DISTINCT FROM OLD.pending_proof
            OR NOT EXISTS (SELECT 1 FROM trust.proof_given AS p
                WHERE p.id = NEW.pending_proof AND p.party_id = NEW.party_id)) THEN
        RAISE EXCEPTION 'a looser choice waits, with its confirmation' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_choice BEFORE INSERT OR UPDATE ON trust.choice
    FOR EACH ROW EXECUTE FUNCTION trust.guard_choice();

CREATE TABLE trust.trusted_person (
    cause_id uuid NOT NULL,
    relation_id uuid PRIMARY KEY DEFAULT uuidv7(),
    party_id uuid NOT NULL,
    trusted_party_id uuid NOT NULL,
    above_minor bigint NOT NULL CHECK (above_minor >= 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    also text[] NOT NULL CHECK (also <@ ARRAY['first_payment', 'cash_out', 'abroad']),
    state text NOT NULL CHECK (state IN ('invited', 'active', 'leaving', 'ended')),
    invited_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    active_at timestamptz,
    ends_at timestamptz,
    ended_why text CHECK (ended_why IN
        ('declined', 'withdrawn', 'expired', 'loosened', 'resigned')),
    -- A looser scope that starts as a new row when this one ends.
    next_above bigint CHECK (next_above >= 0),
    next_also text[] CHECK (next_also <@ ARRAY['first_payment', 'cash_out', 'abroad']),
    follows uuid UNIQUE REFERENCES trust.trusted_person,
    -- trust.trustedFor at the time of acceptance.
    serves_most smallint CHECK (serves_most BETWEEN 1 AND 20),
    -- The scope of a person who resigned stays until it is replaced or released.
    scope_held boolean NOT NULL DEFAULT false,
    released_at timestamptz,
    CHECK (party_id <> trusted_party_id),
    CHECK ((state = 'ended') = (ended_why IS NOT NULL)),
    CHECK (state <> 'leaving' OR ends_at IS NOT NULL),
    CHECK (state NOT IN ('invited', 'active') OR ends_at IS NULL),
    CHECK (state NOT IN ('active', 'leaving')
        OR (active_at IS NOT NULL AND serves_most IS NOT NULL)),
    CHECK ((next_above IS NULL) = (next_also IS NULL)),
    CHECK (next_above IS NULL OR state IN ('leaving', 'ended')),
    CHECK (NOT scope_held OR state = 'ended'));
CREATE UNIQUE INDEX trusted_pair_live ON trust.trusted_person (party_id, trusted_party_id)
    WHERE state <> 'ended';
CREATE INDEX trusted_shown ON trust.trusted_person (party_id, invited_at)
    WHERE state <> 'ended' OR scope_held;
CREATE INDEX trusted_serves ON trust.trusted_person (trusted_party_id)
    WHERE state IN ('active', 'leaving');
CREATE INDEX trusted_leaving ON trust.trusted_person (ends_at) WHERE state = 'leaving';
CREATE INDEX trusted_invited ON trust.trusted_person (invited_at) WHERE state = 'invited';
CREATE INDEX trusted_released ON trust.trusted_person (released_at)
    WHERE scope_held AND released_at IS NOT NULL;
SELECT kit.keep('trust.trusted_person', 'state');

-- At most two for a person, at most trustedFor for one trusted person, also for two at the same
-- moment; a looser scope only after its time.
CREATE FUNCTION trust.guard_trusted() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        PERFORM pg_advisory_xact_lock(7602, hashtext(NEW.party_id::text));
        NEW.invited_at := transaction_timestamp();
        IF NEW.scope_held THEN
            RAISE EXCEPTION 'a relation begins invited' USING ERRCODE = 'WC003';
        ELSIF NEW.state = 'invited' AND NEW.follows IS NULL THEN
            IF (SELECT count(*) FROM trust.trusted_person AS t
                    WHERE t.party_id = NEW.party_id AND t.state <> 'ended') >= 2 THEN
                RAISE EXCEPTION 'two trusted persons at most' USING ERRCODE = 'WC003';
            END IF;
        ELSIF NEW.state <> 'active' OR NOT EXISTS (SELECT 1 FROM trust.trusted_person AS f
                WHERE f.relation_id = NEW.follows AND f.ended_why = 'loosened'
                AND (f.party_id, f.trusted_party_id, f.currency, f.next_above, f.next_also)
                    = (NEW.party_id, NEW.trusted_party_id, NEW.currency, NEW.above_minor,
                        NEW.also)) THEN
            RAISE EXCEPTION 'a relation begins invited' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.relation_id, NEW.party_id, NEW.trusted_party_id, NEW.currency, NEW.invited_at,
        NEW.follows) IS DISTINCT FROM (OLD.relation_id, OLD.party_id, OLD.trusted_party_id,
        OLD.currency, OLD.invited_at, OLD.follows) THEN
        RAISE EXCEPTION 'whom a relation joins stays' USING ERRCODE = 'WC003';
    END IF;
    IF (NEW.above_minor, NEW.also) IS DISTINCT FROM (OLD.above_minor, OLD.also)
        AND NOT (OLD.state = 'active' AND NEW.state = 'active'
            AND NEW.above_minor <= OLD.above_minor AND NEW.also @> OLD.also) THEN
        RAISE EXCEPTION 'a looser scope acts after its time' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'ended' THEN
        IF NEW.state <> 'ended' OR NEW.ended_why <> OLD.ended_why
            OR (NEW.scope_held AND NOT OLD.scope_held) THEN
            RAISE EXCEPTION 'ended is final' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.released_at IS DISTINCT FROM OLD.released_at AND NEW.released_at IS NOT NULL
            AND NEW.released_at < transaction_timestamp() + interval '4 hours' THEN
            RAISE EXCEPTION 'a looser choice waits' USING ERRCODE = 'WC003';
        END IF;
        IF OLD.scope_held AND NOT NEW.scope_held
            AND (OLD.released_at IS NULL OR OLD.released_at > transaction_timestamp())
            AND NOT EXISTS (SELECT 1 FROM trust.trusted_person AS t
                WHERE t.party_id = OLD.party_id AND t.state = 'active'
                AND t.currency = OLD.currency AND t.above_minor <= OLD.above_minor
                AND t.also @> OLD.also) THEN
            RAISE EXCEPTION 'the scope stays' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.state = OLD.state THEN
        IF (NEW.ends_at, NEW.next_above, NEW.next_also, NEW.active_at)
            IS DISTINCT FROM (OLD.ends_at, OLD.next_above, OLD.next_also, OLD.active_at)
            OR NEW.scope_held THEN
            RAISE EXCEPTION 'a waiting change does not move' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state = 'invited' AND NEW.state = 'active' THEN
        IF OLD.invited_at <= transaction_timestamp() - interval '7 days' THEN
            RAISE EXCEPTION 'the invitation is over' USING ERRCODE = 'WC003';
        END IF;
        PERFORM pg_advisory_xact_lock(7603, hashtext(NEW.trusted_party_id::text));
        IF (SELECT count(*) FROM trust.trusted_person AS t
                WHERE t.trusted_party_id = NEW.trusted_party_id
                AND t.state IN ('active', 'leaving')) >= coalesce(NEW.serves_most, 0) THEN
            RAISE EXCEPTION 'serves too many' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state = 'invited' AND NEW.state = 'ended'
        AND (NEW.ended_why IN ('declined', 'withdrawn') OR (NEW.ended_why = 'expired'
            AND OLD.invited_at <= transaction_timestamp() - interval '7 days')) THEN
        NULL;
    ELSIF OLD.state = 'active' AND NEW.state = 'leaving' THEN
        IF NEW.ends_at < transaction_timestamp() + interval '4 hours' THEN
            RAISE EXCEPTION 'a looser choice waits' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state = 'leaving' AND NEW.state = 'active' THEN
        IF OLD.ends_at <= transaction_timestamp() OR NEW.next_above IS NOT NULL THEN
            RAISE EXCEPTION 'the time to withdraw is over' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state = 'leaving' AND NEW.state = 'ended' AND NEW.ended_why = 'loosened' THEN
        IF OLD.ends_at > transaction_timestamp()
            OR (NEW.next_above, NEW.next_also) IS DISTINCT FROM (OLD.next_above, OLD.next_also) THEN
            RAISE EXCEPTION 'a looser choice acts after its time' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state IN ('active', 'leaving') AND NEW.state = 'ended'
        AND NEW.ended_why = 'resigned' THEN
        NEW.scope_held := true;
        NEW.released_at := CASE WHEN OLD.state = 'leaving' AND OLD.next_above IS NULL
            THEN OLD.ends_at END;
    ELSE
        RAISE EXCEPTION 'no way from % to %', OLD.state, NEW.state USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'ended' AND NEW.ended_why <> 'resigned' AND NEW.scope_held THEN
        RAISE EXCEPTION 'only a resignation holds a scope' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_trusted BEFORE INSERT OR UPDATE ON trust.trusted_person
    FOR EACH ROW EXECUTE FUNCTION trust.guard_trusted();
