-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- PTY-093: a death recorded in error is taken back by two members of staff with a reason.
CREATE TABLE party.death_reversal (
    party_id uuid NOT NULL REFERENCES party.party (id),
    first_actor text NOT NULL,
    reason_code text NOT NULL CHECK (reason_code ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    second_actor text,
    asked_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    confirmed_at timestamptz,
    cause_id uuid NOT NULL,
    CONSTRAINT death_reversal_two_persons
        CHECK (second_actor IS DISTINCT FROM first_actor),
    CONSTRAINT death_reversal_confirmed_by_two
        CHECK ((confirmed_at IS NULL) = (second_actor IS NULL))
);
CREATE UNIQUE INDEX death_reversal_open ON party.death_reversal (party_id)
    WHERE confirmed_at IS NULL;
CREATE INDEX death_reversal_by_party ON party.death_reversal (party_id, confirmed_at);
SELECT kit.keep('party.death_reversal', 'state');
REVOKE INSERT, UPDATE, DELETE ON party.death_reversal FROM party_write;

-- The restriction that only a new identity check lifts; party.SetStatus has no such source.
ALTER TABLE party.restriction DROP CONSTRAINT restriction_source_check;
ALTER TABLE party.restriction ADD CONSTRAINT restriction_source_check
    CHECK (source IN ('risk', 'staff', 'court_order', 'identity'));

-- The way from deceased back to restricted stands only for a confirmation of this transaction.
CREATE FUNCTION party.check_death_reversal() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state = 'deceased' AND NEW.state = 'restricted' AND NOT EXISTS (
        SELECT FROM party.death_reversal AS d
        WHERE d.party_id = NEW.id AND d.confirmed_at = transaction_timestamp())
    THEN
        RAISE EXCEPTION 'a death is taken back by two' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER party_death_reversal BEFORE UPDATE ON party.party
    FOR EACH ROW EXECUTE FUNCTION party.check_death_reversal();
ALTER TABLE party.party ENABLE ALWAYS TRIGGER party_death_reversal;

CREATE OR REPLACE FUNCTION party.check_party() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'prospect' OR NEW.level <> 'level0' THEN
            RAISE EXCEPTION 'a party begins as a prospect' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.state = 'erased' OR NEW.id <> OLD.id OR NEW.kind <> OLD.kind THEN
        RAISE EXCEPTION 'this party does not change' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
        ('prospect', 'active'), ('prospect', 'erased'), ('prospect', 'closed'),
        ('active', 'restricted'), ('restricted', 'active'), ('active', 'deceased'),
        ('restricted', 'deceased'), ('closed', 'deceased'), ('active', 'closed'),
        ('restricted', 'closed'), ('closed', 'active'), ('deceased', 'closed'),
        ('closed', 'erased'), ('deceased', 'restricted'))
    THEN
        RAISE EXCEPTION 'no such way between states' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

-- The dead return only by that confirmation.
CREATE OR REPLACE FUNCTION party.check_merged() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state <> OLD.state AND NEW.state <> 'erased'
        AND EXISTS (SELECT FROM party.alias AS a WHERE a.alias_id = NEW.id)
    THEN
        RAISE EXCEPTION 'an alias does not return' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.died AND (NOT NEW.died OR NEW.state IN ('prospect', 'active', 'restricted'))
        AND NOT (NEW.state = 'restricted' AND EXISTS (SELECT FROM party.death_reversal AS d
            WHERE d.party_id = NEW.id AND d.confirmed_at = transaction_timestamp()))
    THEN
        RAISE EXCEPTION 'a death is not undone here' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.level <> OLD.level AND NEW.level IN ('level2', 'level3')
        AND party.under_review(NEW.id)
    THEN
        RAISE EXCEPTION 'a duplicate case is open' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

-- Outcomes: proposed, done, same_person, state, not_found.
CREATE FUNCTION party.cancel_death(p_id uuid, p_actor text, p_reason text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held text;
    asked text;
BEGIN
    SELECT p.state INTO held FROM party.party AS p WHERE p.id = p_id FOR NO KEY UPDATE;
    IF held IS NULL OR held = 'erased' THEN
        RETURN 'not_found';
    END IF;
    IF held <> 'deceased' THEN
        RETURN 'state';
    END IF;
    SELECT d.first_actor INTO asked FROM party.death_reversal AS d
        WHERE d.party_id = p_id AND d.confirmed_at IS NULL FOR UPDATE;
    IF asked IS NULL THEN
        INSERT INTO party.death_reversal (party_id, first_actor, reason_code)
            VALUES (p_id, p_actor, p_reason);
        RETURN 'proposed';
    END IF;
    IF asked = p_actor THEN
        RETURN 'same_person';
    END IF;
    UPDATE party.death_reversal SET second_actor = p_actor,
        confirmed_at = transaction_timestamp()
        WHERE party_id = p_id AND confirmed_at IS NULL;
    INSERT INTO party.restriction (party_id, source, reason_code)
        VALUES (p_id, 'identity', 'death_reversed') ON CONFLICT DO NOTHING;
    UPDATE party.party SET state = 'restricted', died = false, etag = etag + 1
        WHERE id = p_id;
    INSERT INTO party.history (party_id, field, source, actor)
        VALUES (p_id, 'state', 'staff', p_actor);
    RETURN 'done';
END;
$$;

-- A new identity check lifts its restriction; true when the party is active again.
CREATE FUNCTION party.identity_checked(p_id uuid) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE party.restriction SET lifted_at = clock_timestamp()
        WHERE party_id = p_id AND source = 'identity' AND lifted_at IS NULL;
    IF NOT FOUND OR EXISTS (SELECT FROM party.restriction AS r
            WHERE r.party_id = p_id AND r.lifted_at IS NULL) THEN
        RETURN false;
    END IF;
    UPDATE party.party SET state = 'active', etag = etag + 1
        WHERE id = p_id AND state = 'restricted';
    RETURN FOUND;
END;
$$;

REVOKE EXECUTE ON FUNCTION party.cancel_death(uuid, text, text), party.identity_checked(uuid),
    party.check_death_reversal() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION party.cancel_death(uuid, text, text), party.identity_checked(uuid)
    TO party_write;
