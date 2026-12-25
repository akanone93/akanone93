-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Term deposits. Rate and terms are fixed at opening; a state only follows the diagram; what
-- is paid out is bounded here by amount, rate and days.

CREATE TABLE savings.deposit (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    owner_party uuid NOT NULL,
    source_wallet uuid NOT NULL,
    currency text NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    remaining bigint NOT NULL CHECK (remaining >= 0 AND remaining <= amount),
    rate_ppm integer NOT NULL CHECK (rate_ppm BETWEEN 0 AND 1000000),
    early_rate_ppm integer NOT NULL CHECK (early_rate_ppm BETWEEN 0 AND rate_ppm),
    tax_ppm integer NOT NULL CHECK (tax_ppm BETWEEN 0 AND 1000000),
    day_count text NOT NULL CHECK (day_count IN ('actual_365', 'actual_360', 'actual_actual')),
    partial_allowed boolean NOT NULL,
    minimum bigint NOT NULL CHECK (minimum > 0),
    terms_version integer NOT NULL,
    product_code text NOT NULL,
    term_days integer NOT NULL CHECK (term_days > 0),
    opened_on date NOT NULL,
    matures_on date NOT NULL CHECK (matures_on > opened_on),
    choice text NOT NULL CHECK (choice IN ('pay_out', 'renew_principal', 'renew_all')),
    connected boolean NOT NULL,
    state text NOT NULL DEFAULT 'opening' CHECK (state IN
        ('opening', 'open', 'failed', 'closing', 'closed', 'matured', 'renewed', 'paid_out')),
    request_key text NOT NULL UNIQUE,
    request_content text NOT NULL,
    verification_code text NOT NULL UNIQUE,
    certificate_ref uuid,
    closings integer NOT NULL DEFAULT 0,
    close_key text,
    close_amount bigint CHECK (close_amount > 0),
    close_interest bigint CHECK (close_interest >= 0),
    close_tax bigint CHECK (close_tax >= 0 AND close_tax <= close_interest),
    ended_on date,
    told_before integer NOT NULL DEFAULT 99,
    CHECK (NOT connected OR choice = 'pay_out')
);
CREATE INDEX deposit_owner ON savings.deposit (owner_party, id);
CREATE INDEX deposit_due ON savings.deposit (matures_on, id) WHERE state = 'open';
CREATE INDEX deposit_waiting ON savings.deposit (id)
    WHERE state IN ('opening', 'closing', 'matured');
SELECT kit.keep('savings.deposit', 'state');

CREATE FUNCTION savings.guard_deposit() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.owner_party, NEW.source_wallet, NEW.currency, NEW.amount, NEW.rate_ppm,
        NEW.early_rate_ppm, NEW.tax_ppm, NEW.opened_on, NEW.matures_on, NEW.connected)
        IS DISTINCT FROM (OLD.owner_party, OLD.source_wallet, OLD.currency, OLD.amount,
        OLD.rate_ppm, OLD.early_rate_ppm, OLD.tax_ppm, OLD.opened_on, OLD.matures_on,
        OLD.connected)
    THEN
        RAISE EXCEPTION 'what was fixed at opening stays' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state IN ('failed', 'closed', 'renewed', 'paid_out') OR NEW.remaining > OLD.remaining
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('opening', 'open'), ('opening', 'failed'), ('open', 'closing'),
            ('closing', 'open'), ('closing', 'closed'), ('open', 'matured'),
            ('matured', 'renewed'), ('matured', 'paid_out')))
    THEN
        RAISE EXCEPTION 'a deposit follows its states' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER deposit_guard BEFORE UPDATE ON savings.deposit
    FOR EACH ROW EXECUTE FUNCTION savings.guard_deposit();

-- The deposit of a request, the same for every repeat: its ID, or OTHER.
CREATE FUNCTION savings.new_deposit(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d savings.deposit := jsonb_populate_record(NULL::savings.deposit, p);
    found savings.deposit;
BEGIN
    INSERT INTO savings.deposit (id, owner_party, source_wallet, currency, amount, remaining,
        rate_ppm, early_rate_ppm, tax_ppm, day_count, partial_allowed, minimum, terms_version,
        product_code, term_days, opened_on, matures_on, choice, connected, request_key,
        request_content, verification_code)
    VALUES (d.id, d.owner_party, d.source_wallet, d.currency, d.amount, d.amount, d.rate_ppm,
        d.early_rate_ppm, d.tax_ppm, d.day_count, d.partial_allowed, d.minimum,
        d.terms_version, d.product_code, d.term_days, d.opened_on, d.matures_on, d.choice,
        d.connected, d.request_key, d.request_content, d.verification_code)
    ON CONFLICT (request_key) DO NOTHING;
    SELECT x.* INTO found FROM savings.deposit AS x WHERE x.request_key = d.request_key;
    RETURN CASE WHEN found.request_content = d.request_content
        THEN found.id::text ELSE 'OTHER' END;
END;
$$;

-- opening to open or failed, matured to renewed or paid out: DONE or NONE.
CREATE FUNCTION savings.settle_deposit(p_id uuid, p_from text, p_to text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE savings.deposit SET state = p_to,
        remaining = CASE WHEN p_to IN ('renewed', 'paid_out') THEN 0 ELSE remaining END
    WHERE id = p_id AND state = p_from;
    RETURN CASE WHEN FOUND THEN 'DONE' ELSE 'NONE' END;
END;
$$;

-- CLAIMED, AGAIN for the same request, STATE, PARTIAL, or OVER for too much interest.
CREATE FUNCTION savings.claim_closing(
    p_id uuid, p_key text, p_amount bigint, p_interest bigint, p_tax bigint, p_today text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d savings.deposit;
BEGIN
    SELECT x.* INTO d FROM savings.deposit AS x WHERE x.id = p_id FOR UPDATE;
    IF d.close_key = p_key THEN
        RETURN 'AGAIN';
    END IF;
    IF d.state <> 'open' OR d.matures_on <= p_today::date THEN
        RETURN 'STATE';
    END IF;
    IF p_amount > d.remaining OR (p_amount < d.remaining
        AND (NOT d.partial_allowed OR d.remaining - p_amount < d.minimum))
    THEN
        RETURN 'PARTIAL';
    END IF;
    IF p_interest > ceil(p_amount::numeric * d.rate_ppm * (p_today::date - d.opened_on)
        / 360000000)
    THEN
        RETURN 'OVER';
    END IF;
    UPDATE savings.deposit SET state = 'closing', close_key = p_key, close_amount = p_amount,
        close_interest = p_interest, close_tax = p_tax, closings = closings + 1
    WHERE id = p_id;
    RETURN 'CLAIMED';
END;
$$;

-- The closing is booked, or has failed and the deposit is open again.
CREATE FUNCTION savings.end_closing(p_id uuid, p_booked boolean) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE savings.deposit SET
        remaining = CASE WHEN p_booked THEN remaining - close_amount ELSE remaining END,
        state = CASE WHEN p_booked AND remaining = close_amount THEN 'closed' ELSE 'open' END,
        close_key = CASE WHEN p_booked THEN close_key END
    WHERE id = p_id AND state = 'closing';
    RETURN CASE WHEN FOUND THEN 'DONE' ELSE 'NONE' END;
END;
$$;

-- Until the end of the business day before the end date: DONE, LATE or STATE.
CREATE FUNCTION savings.choose_maturity(p_id uuid, p_choice text, p_today text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d savings.deposit;
BEGIN
    SELECT x.* INTO d FROM savings.deposit AS x WHERE x.id = p_id FOR UPDATE;
    IF d.matures_on <= p_today::date THEN
        RETURN 'LATE';
    END IF;
    IF d.state <> 'open' THEN
        RETURN 'STATE';
    END IF;
    UPDATE savings.deposit SET choice = p_choice WHERE id = p_id;
    RETURN 'DONE';
END;
$$;

-- An open deposit whose end date is reached; interest is counted to this day.
CREATE FUNCTION savings.mature(p_today text) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (
        SELECT d.id FROM savings.deposit AS d
        WHERE d.state = 'open' AND d.matures_on <= p_today::date
        ORDER BY d.id LIMIT 500 FOR UPDATE
    ), done AS (
        UPDATE savings.deposit AS d SET state = 'matured', ended_on = p_today::date
        FROM due WHERE d.id = due.id
        RETURNING d.id
    )
    SELECT coalesce(string_agg(id::text, ' '), '') FROM done;
$$;

-- The notices 14, 3 and 0 days before the end date, each once: the deposits to tell of.
CREATE FUNCTION savings.note_maturing(p_today text, p_days bigint) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (
        SELECT d.id FROM savings.deposit AS d
        WHERE d.state = 'open' AND d.matures_on <= p_today::date + p_days::integer
            AND d.told_before > p_days
        ORDER BY d.id LIMIT 500 FOR UPDATE
    ), done AS (
        UPDATE savings.deposit AS d SET told_before = p_days
        FROM due WHERE d.id = due.id
        RETURNING d.id
    )
    SELECT coalesce(string_agg(id::text, ' '), '') FROM done;
$$;

CREATE FUNCTION savings.set_certificate(p_id uuid, p_ref uuid) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE savings.deposit SET certificate_ref = p_ref
    WHERE id = p_id AND certificate_ref IS NULL;
    SELECT 'DONE';
$$;

REVOKE INSERT, UPDATE, DELETE ON savings.deposit FROM savings_write;
GRANT EXECUTE ON FUNCTION savings.new_deposit(jsonb),
    savings.settle_deposit(uuid, text, text),
    savings.claim_closing(uuid, text, bigint, bigint, bigint, text),
    savings.end_closing(uuid, boolean), savings.choose_maturity(uuid, text, text),
    savings.mature(text), savings.note_maturing(text, bigint),
    savings.set_certificate(uuid, uuid) TO savings_write;

CREATE FUNCTION savings.deposit_row(p_id uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    RETURN (SELECT to_jsonb(d)::text FROM savings.deposit AS d WHERE d.id = p_id);
END;
$$;
GRANT EXECUTE ON FUNCTION savings.deposit_row(uuid) TO savings_write;

-- The matured deposit ends and its successor opens in one step.
CREATE FUNCTION savings.renew_deposit(p_old uuid, p_new uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE savings.deposit SET state = 'renewed', remaining = 0
    WHERE id = p_old AND state = 'matured';
    IF NOT FOUND THEN
        RETURN 'NONE';
    END IF;
    UPDATE savings.deposit SET state = 'open'
    WHERE id = p_new AND state = 'opening' AND request_key = 'renew:' || p_old::text;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'a renewal needs its successor' USING ERRCODE = 'WC003';
    END IF;
    RETURN 'DONE';
END;
$$;
GRANT EXECUTE ON FUNCTION savings.renew_deposit(uuid, uuid) TO savings_write;
