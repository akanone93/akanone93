-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The guarantor (LND-104, LND-105, W-0025): what is shown, the code, the answer and the
-- notices. A guarantee is released only by the triggers below, never by a statement of the
-- module itself.
ALTER TABLE lending.offer ADD COLUMN needs_guarantor boolean NOT NULL DEFAULT false;

-- The one version of an offer that the borrower saw and the guarantor is shown.
CREATE TABLE lending.guarantee_view (
    application_id text NOT NULL,
    offer_version integer NOT NULL,
    content text NOT NULL CHECK (octet_length(content) <= 131072),
    view_hash text NOT NULL,
    total_to_pay bigint NOT NULL CHECK (total_to_pay > 0),
    liability bigint NOT NULL,
    wait_seconds integer NOT NULL CHECK (wait_seconds BETWEEN 0 AND 604800),
    documents_required jsonb NOT NULL CHECK (documents_required ? 'guarantee'),
    guarantee_ref text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (application_id, offer_version),
    FOREIGN KEY (application_id, offer_version) REFERENCES lending.offer,
    CHECK (liability > 0 AND liability <= total_to_pay)
);
SELECT kit.keep('lending.guarantee_view', 'history');

CREATE FUNCTION lending.guard_guarantee_view() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.total_to_pay IS DISTINCT FROM (
        SELECT sum((r->>'principal')::bigint + (r->>'interest')::bigint + (r->>'fees')::bigint)
        FROM lending.offer AS o, jsonb_array_elements(o.schedule) AS r
        WHERE o.application_id = NEW.application_id AND o.version = NEW.offer_version) THEN
        RAISE EXCEPTION 'the total is that of the offer' USING ERRCODE = 'WC003';
    END IF;
    NEW.view_hash := encode(sha256(convert_to(NEW.content, 'UTF8')), 'hex');
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON lending.guarantee_view
    FOR EACH ROW EXECUTE FUNCTION lending.guard_guarantee_view();
ALTER TABLE lending.guarantee_view ENABLE ALWAYS TRIGGER guard;

CREATE TABLE lending.guarantee (
    id uuid PRIMARY KEY,
    application_id text NOT NULL,
    offer_version integer NOT NULL,
    borrower text NOT NULL,
    party_id text NOT NULL,
    code_hash text NOT NULL UNIQUE CHECK (code_hash ~ '^[0-9a-f]{64}$'),
    state text NOT NULL DEFAULT 'invited'
        CHECK (state IN ('invited', 'accepted', 'declined', 'lapsed', 'released')),
    guarantor_party_id text CHECK (guarantor_party_id ~ '^pty_[0-9a-z]{26}$'),
    viewed_at timestamptz,
    opened jsonb NOT NULL DEFAULT '[]' CHECK (octet_length(opened::text) <= 1024),
    informed boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    FOREIGN KEY (application_id, offer_version) REFERENCES lending.guarantee_view,
    CHECK (guarantor_party_id NOT IN (borrower, party_id)),
    CHECK (state NOT IN ('accepted', 'declined', 'released') OR guarantor_party_id IS NOT NULL)
);
CREATE UNIQUE INDEX guarantee_live ON lending.guarantee (application_id)
    WHERE state IN ('invited', 'accepted');
CREATE INDEX guarantee_application ON lending.guarantee (application_id);
CREATE INDEX guarantee_guarantor ON lending.guarantee (guarantor_party_id, id);
CREATE INDEX guarantee_uninformed ON lending.guarantee (id)
    WHERE state = 'accepted' AND NOT informed;
SELECT kit.keep('lending.guarantee', 'state');

-- Whether the offer of a guarantee can still be accepted.
CREATE FUNCTION lending.offer_stands(p_application text, p_version integer) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM lending.offer AS o
        JOIN lending.application AS a ON a.id = o.application_id
        WHERE o.application_id = p_application AND o.version = p_version AND a.state = 'offered'
            AND NOT o.void AND o.valid_until > transaction_timestamp()
            AND NOT EXISTS (SELECT 1 FROM lending.offer AS n
                WHERE n.application_id = o.application_id AND n.version > o.version));
$$;
REVOKE ALL ON FUNCTION lending.offer_stands(text, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION lending.offer_stands(text, integer) TO lending_write, lending_read;

CREATE FUNCTION lending.guard_guarantee() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'invited' OR NEW.guarantor_party_id IS NOT NULL
            OR NEW.viewed_at IS NOT NULL OR NEW.opened <> '[]' OR NEW.informed
            OR NOT lending.offer_stands(NEW.application_id, NEW.offer_version)
            OR NOT EXISTS (SELECT 1 FROM lending.application AS a WHERE a.id = NEW.application_id
                AND a.borrower = NEW.borrower AND a.party_id = NEW.party_id) THEN
            RAISE EXCEPTION 'an invitation follows a standing offer' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.application_id, NEW.offer_version, NEW.borrower, NEW.party_id,
            NEW.code_hash)
        IS DISTINCT FROM (OLD.id, OLD.application_id, OLD.offer_version, OLD.borrower,
            OLD.party_id, OLD.code_hash)
        OR (OLD.guarantor_party_id IS NOT NULL
            AND NEW.guarantor_party_id IS DISTINCT FROM OLD.guarantor_party_id)
        OR (OLD.informed AND NOT NEW.informed) OR NOT NEW.opened @> OLD.opened
        OR OLD.state IN ('declined', 'lapsed', 'released') THEN
        RAISE EXCEPTION 'a guarantee does not change so' USING ERRCODE = 'WC003';
    END IF;
    -- The first full view is timed by the database, once.
    IF OLD.viewed_at IS NOT NULL THEN
        NEW.viewed_at := OLD.viewed_at;
    ELSIF NEW.viewed_at IS NOT NULL THEN
        NEW.viewed_at := transaction_timestamp();
    END IF;
    IF NEW.state <> OLD.state THEN
        IF (OLD.state, NEW.state) NOT IN (('invited', 'accepted'), ('invited', 'declined'),
                ('invited', 'lapsed'), ('accepted', 'released'))
            OR (NEW.state = 'released' AND pg_trigger_depth() < 2) THEN
            RAISE EXCEPTION 'no such change of state' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state = 'accepted' AND NOT EXISTS (SELECT 1 FROM lending.guarantee_view AS v
            WHERE v.application_id = NEW.application_id AND v.offer_version = NEW.offer_version
                AND OLD.viewed_at + make_interval(secs => v.wait_seconds)
                    <= transaction_timestamp()
                AND NEW.opened @> v.documents_required
                AND lending.offer_stands(v.application_id, v.offer_version)) THEN
            RAISE EXCEPTION 'this guarantee cannot be accepted yet' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON lending.guarantee
    FOR EACH ROW EXECUTE FUNCTION lending.guard_guarantee();
ALTER TABLE lending.guarantee ENABLE ALWAYS TRIGGER guard;

-- The refused tries of codes, for each person and phone.
CREATE TABLE lending.code_try (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    party text NOT NULL,
    device text,
    tried_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
CREATE INDEX code_try_party ON lending.code_try (party, tried_at);
CREATE INDEX code_try_device ON lending.code_try (device, tried_at);
SELECT kit.keep('lending.code_try', 'history');

-- The guarantee that a code gives this person, or nothing: the same nothing for a wrong, used
-- or ended code, for a person who cannot be a guarantor and after too many tries. The first
-- person who may is bound to it.
CREATE FUNCTION lending.open_code(p_party text, p_device text, p_hash text, p_eligible boolean)
RETURNS uuid LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found lending.guarantee;
BEGIN
    PERFORM pg_advisory_xact_lock(7410, hashtext(p_party));
    IF p_device IS NOT NULL THEN
        PERFORM pg_advisory_xact_lock(7411, hashtext(p_device));
    END IF;
    IF (SELECT count(*) FROM lending.code_try AS t WHERE t.party = p_party
            AND t.tried_at > transaction_timestamp() - interval '24 hours') >= 5
        OR (SELECT count(*) FROM lending.code_try AS t WHERE t.device = p_device
            AND t.tried_at > transaction_timestamp() - interval '24 hours') >= 10 THEN
        RETURN NULL;
    END IF;
    SELECT g.* INTO found FROM lending.guarantee AS g
    WHERE g.code_hash = p_hash AND p_party NOT IN (g.borrower, g.party_id)
        AND (g.guarantor_party_id = p_party OR (g.guarantor_party_id IS NULL AND p_eligible))
        AND (g.state = 'accepted' OR (g.state = 'invited'
            AND lending.offer_stands(g.application_id, g.offer_version)))
    FOR UPDATE;
    IF found.id IS NULL THEN
        INSERT INTO lending.code_try (party, device) VALUES (p_party, p_device);
        RETURN NULL;
    END IF;
    IF found.guarantor_party_id IS NULL THEN
        UPDATE lending.guarantee SET guarantor_party_id = p_party WHERE id = found.id;
    END IF;
    RETURN found.id;
END;
$$;
REVOKE ALL ON FUNCTION lending.open_code(text, text, text, boolean) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION lending.open_code(text, text, text, boolean) TO lending_write;

-- What an accepted guarantor is still to be told about a loan (LND-105).
CREATE TABLE lending.guarantee_notice (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    guarantee_id uuid NOT NULL REFERENCES lending.guarantee (id),
    loan_id text NOT NULL REFERENCES lending.loan (id),
    code text NOT NULL CHECK (code IN ('overdue', 'late_31_60', 'late_61_90', 'late_90_plus',
        'closed', 'released')),
    sent boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL
);
CREATE UNIQUE INDEX guarantee_first_overdue ON lending.guarantee_notice (guarantee_id)
    WHERE code = 'overdue';
CREATE INDEX guarantee_notice_open ON lending.guarantee_notice (id) WHERE NOT sent;
SELECT kit.keep('lending.guarantee_notice', 'state');

-- An application or offer that ends takes its guarantee with it.
CREATE FUNCTION lending.end_guarantee() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    ended text;
BEGIN
    ended := CASE TG_TABLE_NAME WHEN 'application' THEN to_jsonb(NEW)->>'id'
        ELSE to_jsonb(NEW)->>'application_id' END;
    UPDATE lending.guarantee SET state =
        CASE state WHEN 'invited' THEN 'lapsed' ELSE 'released' END
    WHERE application_id = ended AND state IN ('invited', 'accepted');
    RETURN NULL;
END;
$$;
CREATE TRIGGER end_guarantee AFTER UPDATE ON lending.application
    FOR EACH ROW WHEN (NEW.state IN ('withdrawn', 'expired') AND OLD.state <> NEW.state)
    EXECUTE FUNCTION lending.end_guarantee();
CREATE TRIGGER end_guarantee AFTER UPDATE ON lending.offer
    FOR EACH ROW WHEN (NEW.void AND NOT OLD.void) EXECUTE FUNCTION lending.end_guarantee();
CREATE TRIGGER end_guarantee_new AFTER INSERT ON lending.offer
    FOR EACH ROW WHEN (NEW.version > 1) EXECUTE FUNCTION lending.end_guarantee();
ALTER TABLE lending.application ENABLE ALWAYS TRIGGER end_guarantee;
ALTER TABLE lending.offer ENABLE ALWAYS TRIGGER end_guarantee;
ALTER TABLE lending.offer ENABLE ALWAYS TRIGGER end_guarantee_new;

-- A loan needs the guarantee that its offer asks for, also when the payout is started; its
-- guarantor has been informed.
CREATE FUNCTION lending.need_guarantee() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held lending.guarantee;
BEGIN
    SELECT g.* INTO held FROM lending.guarantee AS g
    WHERE g.application_id = NEW.application_id AND g.offer_version = NEW.offer_version
        AND g.state = 'accepted' FOR SHARE;
    IF (held.id IS NOT NULL AND NOT held.informed) OR (held.id IS NULL AND EXISTS (
        SELECT 1 FROM lending.offer AS o WHERE o.application_id = NEW.application_id
            AND o.version = NEW.offer_version AND o.needs_guarantor)) THEN
        RAISE EXCEPTION 'the loan needs its guarantor' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guarantee BEFORE INSERT ON lending.loan
    FOR EACH ROW EXECUTE FUNCTION lending.need_guarantee();
CREATE TRIGGER guarantee_payout BEFORE UPDATE ON lending.loan
    FOR EACH ROW WHEN (OLD.state = 'accepted' AND NEW.state = 'disbursing')
    EXECUTE FUNCTION lending.need_guarantee();
ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER guarantee;
ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER guarantee_payout;

-- Arrears and closure are noted for the guarantor; closure releases.
CREATE FUNCTION lending.tell_guarantor() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held uuid;
BEGIN
    SELECT g.id INTO held FROM lending.guarantee AS g
    WHERE g.application_id = NEW.application_id AND g.state = 'accepted';
    IF held IS NULL THEN
        RETURN NULL;
    END IF;
    IF NEW.state = 'overdue' AND OLD.state <> 'overdue' THEN
        INSERT INTO lending.guarantee_notice (guarantee_id, loan_id, code)
        VALUES (held, NEW.id, 'overdue') ON CONFLICT (guarantee_id) WHERE code = 'overdue'
        DO NOTHING;
    END IF;
    IF NEW.arrears_class IS DISTINCT FROM OLD.arrears_class
        AND NEW.arrears_class IN ('late_31_60', 'late_61_90', 'late_90_plus') THEN
        INSERT INTO lending.guarantee_notice (guarantee_id, loan_id, code)
        VALUES (held, NEW.id, NEW.arrears_class);
    END IF;
    IF NEW.state IN ('repaid', 'cancelled') AND OLD.state <> NEW.state THEN
        INSERT INTO lending.guarantee_notice (guarantee_id, loan_id, code)
        VALUES (held, NEW.id, 'closed');
        UPDATE lending.guarantee SET state = 'released' WHERE id = held;
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER tell_guarantor AFTER UPDATE ON lending.loan
    FOR EACH ROW EXECUTE FUNCTION lending.tell_guarantor();
ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER tell_guarantor;

-- A new schedule that ends later or costs more was never shown: it releases the guarantor.
CREATE FUNCTION lending.release_on_new_terms() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held uuid;
BEGIN
    SELECT g.id INTO held FROM lending.guarantee AS g
        JOIN lending.loan AS l ON l.application_id = g.application_id
    WHERE l.id = NEW.loan_id AND g.state = 'accepted';
    IF held IS NOT NULL AND EXISTS (
        SELECT 1 FROM (SELECT max(r->>'due') AS last, sum((r->>'principal')::bigint
                + (r->>'interest')::bigint + (r->>'fees')::bigint) AS total
            FROM jsonb_array_elements(NEW.rows) AS r) AS n,
        (SELECT max(r->>'due') AS last, sum((r->>'principal')::bigint
                + (r->>'interest')::bigint + (r->>'fees')::bigint) AS total
            FROM jsonb_array_elements(NEW.replaced) AS r) AS o
        WHERE n.last > o.last OR n.total > o.total) THEN
        INSERT INTO lending.guarantee_notice (guarantee_id, loan_id, code)
        VALUES (held, NEW.loan_id, 'released');
        UPDATE lending.guarantee SET state = 'released' WHERE id = held;
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER release_guarantee AFTER INSERT ON lending.reschedule
    FOR EACH ROW EXECUTE FUNCTION lending.release_on_new_terms();
ALTER TABLE lending.reschedule ENABLE ALWAYS TRIGGER release_guarantee;

-- The loan of an application, held until the end of the transaction: a withdrawal and the
-- start of a payout are one after the other.
CREATE FUNCTION lending.lock_loan_of(p_application text)
RETURNS TABLE (loan_id text, loan_state text)
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    SELECT l.id, l.state FROM lending.loan AS l WHERE l.application_id = p_application
    FOR UPDATE;
$$;
REVOKE ALL ON FUNCTION lending.lock_loan_of(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION lending.lock_loan_of(text) TO lending_write;
