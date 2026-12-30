-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The end of a contract (AGT-114, AGT-115). This module moves no money: `movement` pays, to the
-- account that was the payout account when the end began, with the approval of two persons.

CREATE TABLE agents.termination (
    cause_id uuid NOT NULL,
    agent_row bigint PRIMARY KEY REFERENCES agents.agent,
    account_ref text CHECK (account_ref ~ '^xac_[0-9a-z]{26}$'),
    approved_by text[] NOT NULL DEFAULT '{}',
    approval_no integer NOT NULL DEFAULT 0 CHECK (approval_no >= 0),
    CHECK (cardinality(approved_by) IN (0, 2)),
    CHECK (cardinality(approved_by) = 0 OR approved_by[1] <> approved_by[2]),
    CHECK ((approval_no = 0) = (cardinality(approved_by) = 0))
);
SELECT kit.keep('agents.termination', 'state');

CREATE FUNCTION agents.guard_termination() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.agent_row <> OLD.agent_row OR NEW.approval_no < OLD.approval_no
        OR (OLD.account_ref IS NOT NULL AND NEW.account_ref IS DISTINCT FROM OLD.account_ref)
        THEN
        RAISE EXCEPTION 'the account of an end stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_termination BEFORE UPDATE ON agents.termination
    FOR EACH ROW EXECUTE FUNCTION agents.guard_termination();

CREATE TABLE agents.termination_payout (
    cause_id uuid NOT NULL,
    payout_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    agent_row bigint NOT NULL REFERENCES agents.termination,
    wallet_id text NOT NULL CHECK (wallet_id ~ '^wal_[0-9a-z]{26}$'),
    approval_no integer NOT NULL,
    account_ref text NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    state text NOT NULL DEFAULT 'sending' CHECK (state IN ('sending', 'paid', 'failed')),
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    -- One payment of a wallet for one approval.
    UNIQUE (agent_row, wallet_id, approval_no),
    CHECK ((state = 'paid') = (movement_id IS NOT NULL))
);
CREATE UNIQUE INDEX payout_one_on_its_way ON agents.termination_payout (agent_row, wallet_id)
    WHERE state = 'sending';
SELECT kit.keep('agents.termination_payout', 'state');

CREATE FUNCTION agents.guard_ending_payout() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'sending' OR NOT EXISTS (SELECT FROM agents.termination AS t
            JOIN agents.agent AS a ON a.row_id = t.agent_row
            WHERE t.agent_row = NEW.agent_row AND a.state = 'terminating'
                AND t.approval_no = NEW.approval_no AND t.account_ref = NEW.account_ref
                AND a.payout_account_ref = NEW.account_ref) THEN
            RAISE EXCEPTION 'two persons approve a payment to the account of the end'
                USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state <> 'sending' OR NEW.agent_row <> OLD.agent_row
        OR NEW.wallet_id <> OLD.wallet_id OR NEW.approval_no <> OLD.approval_no
        OR NEW.account_ref <> OLD.account_ref OR NEW.amount_minor <> OLD.amount_minor
        OR NEW.currency <> OLD.currency THEN
        RAISE EXCEPTION 'a payment ends once' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_ending_payout BEFORE INSERT OR UPDATE ON agents.termination_payout
    FOR EACH ROW EXECUTE FUNCTION agents.guard_ending_payout();

-- Whatever begins the end, the account is noted then.
CREATE FUNCTION agents.note_end() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO agents.termination (agent_row, account_ref)
    VALUES (NEW.row_id, NEW.payout_account_ref) ON CONFLICT (agent_row) DO NOTHING;
    RETURN NEW;
END $$;
CREATE TRIGGER note_end AFTER UPDATE ON agents.agent
    FOR EACH ROW WHEN (OLD.state <> 'terminating' AND NEW.state = 'terminating')
    EXECUTE FUNCTION agents.note_end();

CREATE FUNCTION agents.guard_ended() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM agents.termination_payout AS p
            WHERE p.agent_row = NEW.row_id AND p.state = 'sending')
        OR EXISTS (SELECT FROM agents.commission AS c
            WHERE c.receiver_id = NEW.party_id AND c.payout_id IS NULL AND c.state = 'accrued')
    THEN
        RAISE EXCEPTION 'money of this agent is still open' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_ended BEFORE UPDATE ON agents.agent
    FOR EACH ROW WHEN (OLD.state = 'terminating' AND NEW.state = 'terminated')
    EXECUTE FUNCTION agents.guard_ended();

CREATE INDEX service_open_by_agent ON agents.cash_service (agent_id)
    WHERE handover IN ('awaiting', 'unconfirmed', 'disputed');

-- What is open at this agent apart from the balances. A commission below nothing goes to
-- `agent_review`: it is settled before anything is paid out.
CREATE FUNCTION agents.ending_blocked(p_row bigint, p_party text, p_now timestamptz)
RETURNS boolean LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (SELECT sum(c.net_minor) FROM agents.commission AS c WHERE c.receiver_id = p_party
            AND c.payout_id IS NULL AND c.state = 'accrued') <= 0 THEN
        PERFORM agents.errand('closed_report',
            format('commission of %s is owed at its end', p_party), '', p_now);
    END IF;
    RETURN EXISTS (SELECT FROM agents.cash_service AS s WHERE s.agent_id = p_party
            AND s.handover IN ('awaiting', 'unconfirmed', 'disputed'))
        OR EXISTS (SELECT FROM agents.outlet AS o JOIN agents.rebalance AS r
            ON r.outlet_id = o.outlet_id OR r.helper_outlet_id = o.outlet_id
            WHERE o.agent_row = p_row AND r.state IN ('open', 'accepted', 'on_the_way'))
        OR EXISTS (SELECT FROM agents.commission AS c WHERE c.receiver_id = p_party
            AND c.payout_id IS NULL AND c.state = 'accrued')
        OR EXISTS (SELECT FROM agents.commission_payout AS p WHERE p.agent_id = p_party
            AND p.movement_id IS NULL)
        OR EXISTS (SELECT FROM agents.outlet AS o JOIN agents.registration AS g
            ON g.outlet_id = o.outlet_id AND g.state = 'due' WHERE o.agent_row = p_row);
END $$;

-- At the end all that is earned is paid, whatever the rhythm.
CREATE OR REPLACE FUNCTION agents.make_payouts(p_today date, p_page bigint) RETURNS bigint
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    due record;
    made uuid;
    done bigint := 0;
BEGIN
    PERFORM pg_advisory_xact_lock(7326, 0);
    FOR due IN
        SELECT c.receiver_id, c.currency,
            CASE WHEN a.payout_rhythm = 'instant' OR a.state = 'terminating'
                    THEN min(c.item_id::text)
                WHEN a.payout_rhythm = 'daily' THEN (p_today - 1)::text
                ELSE to_char(p_today - interval '1 month', 'YYYY-MM') END AS period,
            sum(c.net_minor)::bigint AS total, array_agg(c.item_id) AS items
        FROM agents.commission AS c
        JOIN agents.agent AS a ON a.party_id = c.receiver_id AND a.state <> 'terminated'
        WHERE c.payout_id IS NULL AND c.state = 'accrued'
            AND (a.payout_rhythm = 'instant' OR a.state = 'terminating'
                OR a.payout_rhythm = 'daily' AND c.earned_on < p_today
                OR a.payout_rhythm = 'monthly' AND c.earned_on < date_trunc('month', p_today))
        GROUP BY c.receiver_id, c.currency, a.payout_rhythm, a.state,
            CASE WHEN a.payout_rhythm = 'instant' AND a.state <> 'terminating'
                THEN c.item_id END
        HAVING sum(c.net_minor) > 0
        ORDER BY c.receiver_id LIMIT p_page
    LOOP
        made := NULL;
        INSERT INTO agents.commission_payout (agent_id, period, currency, amount_minor)
        VALUES (due.receiver_id, due.period, due.currency, due.total)
        ON CONFLICT (agent_id, period, currency) DO NOTHING RETURNING payout_id INTO made;
        IF made IS NOT NULL THEN
            UPDATE agents.commission SET payout_id = made WHERE item_id = ANY (due.items);
            done := done + 1;
        END IF;
    END LOOP;
    RETURN done;
END $$;

CREATE FUNCTION agents.approve_end(p_row bigint, p_staff text) RETURNS boolean
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO agents.termination AS t (agent_row, account_ref, approved_by, approval_no)
    SELECT a.row_id, a.payout_account_ref, string_to_array(p_staff, ','), 1
    FROM agents.agent AS a WHERE a.row_id = p_row
    ON CONFLICT (agent_row) DO UPDATE SET approved_by = excluded.approved_by,
        approval_no = t.approval_no + 1,
        account_ref = coalesce(t.account_ref, excluded.account_ref)
    RETURNING true;
$$;

-- The payment of a wallet for the approval that counts: made once, then only read.
CREATE FUNCTION agents.send_end(p_row bigint, p_wallet text, p_currency text, p_amount bigint,
    OUT payout text, OUT amount bigint, OUT state text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held agents.termination;
BEGIN
    SELECT t.* INTO held FROM agents.termination AS t WHERE t.agent_row = p_row FOR UPDATE;
    INSERT INTO agents.termination_payout (agent_row, wallet_id, approval_no, account_ref,
        currency, amount_minor)
    VALUES (p_row, p_wallet, held.approval_no, held.account_ref, p_currency, p_amount)
    ON CONFLICT DO NOTHING;
    SELECT p.payout_id::text, p.amount_minor, p.state INTO payout, amount, state
    FROM agents.termination_payout AS p WHERE p.agent_row = p_row AND p.wallet_id = p_wallet
    ORDER BY p.approval_no DESC LIMIT 1;
END $$;

GRANT EXECUTE ON FUNCTION agents.ending_blocked(bigint, text, timestamptz),
    agents.approve_end(bigint, text), agents.send_end(bigint, text, text, bigint)
    TO agents_write;

-- The quotes of float movements, to say later whether they may still be submitted.
CREATE TABLE agents.float_quote (
    cause_id uuid NOT NULL,
    quote_id text PRIMARY KEY,
    outlet_id text NOT NULL REFERENCES agents.outlet
);
SELECT kit.keep('agents.float_quote', 'history');
