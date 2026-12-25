-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- After five wrong call codes within 24 hours a member of staff is refused until a team lead
-- has looked (ADR W-0022). Guesses of one member of staff take one lock, so that guesses on
-- two connections are counted one after the other.
CREATE TABLE support.code_block (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    staff text NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    looked_by text,
    looked_at timestamptz,
    reason text,
    cause_id uuid NOT NULL,
    CHECK (num_nonnulls(looked_by, looked_at, reason) IN (0, 3)),
    CHECK (looked_by IS DISTINCT FROM staff));
CREATE UNIQUE INDEX code_block_open ON support.code_block (staff) WHERE looked_at IS NULL;
CREATE INDEX code_block_looked ON support.code_block (staff, looked_at);
SELECT kit.keep('support.code_block', 'state');

CREATE FUNCTION support.guard_code_block() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.looked_at IS NOT NULL THEN
            RAISE EXCEPTION 'a block begins unlooked' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.looked_at IS NOT NULL OR (NEW.id, NEW.staff, NEW.at)
        IS DISTINCT FROM (OLD.id, OLD.staff, OLD.at)
        OR NEW.looked_at IS DISTINCT FROM transaction_timestamp() THEN
        RAISE EXCEPTION 'a block is looked at once' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON support.code_block
    FOR EACH ROW EXECUTE FUNCTION support.guard_code_block();

-- Takes the lock of this member of staff to the end of the transaction.
CREATE FUNCTION support.guesses_blocked(p_staff text) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7509, hashtext(p_staff));
    RETURN EXISTS (SELECT 1 FROM support.code_block AS b
        WHERE b.staff = p_staff AND b.looked_at IS NULL);
END;
$$;
GRANT EXECUTE ON FUNCTION support.guesses_blocked(text) TO support_write;

CREATE FUNCTION support.count_wrong_codes() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7509, hashtext(NEW.staff));
    IF (SELECT count(*) FROM support.call_attempt AS a
            WHERE a.staff = NEW.staff AND a.at > transaction_timestamp() - interval '24 hours'
                AND a.at > coalesce((SELECT max(b.looked_at) FROM support.code_block AS b
                    WHERE b.staff = NEW.staff), '-infinity')) >= 5 THEN
        INSERT INTO support.code_block (staff) VALUES (NEW.staff) ON CONFLICT DO NOTHING;
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER count_wrong_codes AFTER INSERT ON support.call_attempt
    FOR EACH ROW EXECUTE FUNCTION support.count_wrong_codes();

CREATE FUNCTION support.refuse_blocked_proof() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF support.guesses_blocked(NEW.staff_id) THEN
        RAISE EXCEPTION 'this member of staff waits for a team lead' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER refuse_blocked_proof BEFORE UPDATE ON support.call
    FOR EACH ROW WHEN (OLD.used_at IS NULL AND NEW.used_at IS NOT NULL)
    EXECUTE FUNCTION support.refuse_blocked_proof();
