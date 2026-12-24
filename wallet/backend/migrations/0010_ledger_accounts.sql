-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The ledger: accounts and balances (LED-001 to LED-007).
--
-- No role of a part may write a table of this schema. Every change goes through a function that
-- runs with the rights of the owner, checks first and writes only when nothing is refused. A
-- function answers with an outcome: DONE, or the reason of the error in the register. A refusal
-- has changed nothing, so the transaction of the caller stays usable. The tables hold the same
-- rules a second time, as constraints and triggers, for whoever comes past the functions.
--
-- Classes of advisory locks: 7301 one account that is busy, 7302 one business day, 7303 the
-- chain of blocks, 7304 the change of the day, 7305 the roots,
-- 7306 one key of a request.
SELECT kit.add_module('ledger');
SELECT kit.add_part('engine', '{ledger}', '{}');

CREATE TABLE ledger.account (
    id uuid PRIMARY KEY,
    code text NOT NULL CHECK (code ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    class text NOT NULL CHECK (class IN ('asset', 'liability', 'equity', 'income', 'expense')),
    normal_side text NOT NULL CHECK (normal_side IN ('debit', 'credit')),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    owner_ref text CHECK (owner_ref ~ '^[a-z]{3}_[0-9a-hjkmnp-tv-z]{26}$'),
    policy text NOT NULL CHECK (policy IN ('no_overdraft', 'overdraft', 'unbounded')),
    overdraft_limit bigint CHECK (overdraft_limit > 0),
    busy boolean NOT NULL,
    status text NOT NULL DEFAULT 'open'
        CHECK (status IN ('open', 'debit_blocked', 'credit_blocked', 'blocked', 'closed')),
    -- The module that set the block; only this one lifts it.
    blocked_by text CHECK (blocked_by ~ '^[a-z][a-z_-]{0,39}$'),
    -- The number of the proof that blocked the account.
    failed_proof bigint,
    opened_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    closed_at timestamptz,
    cause_id uuid NOT NULL,
    CONSTRAINT account_limit_fits_policy
        CHECK ((policy = 'overdraft') = (overdraft_limit IS NOT NULL)),
    CONSTRAINT account_closed_has_time CHECK ((status = 'closed') = (closed_at IS NOT NULL)),
    CONSTRAINT account_block_has_module
        CHECK ((status IN ('open', 'closed')) = (blocked_by IS NULL)),
    CONSTRAINT account_proof_blocks CHECK (failed_proof IS NULL OR status = 'blocked')
);
COMMENT ON TABLE ledger.account IS 'Accounts of the ledger. owner_ref is an ID, never a name.';
-- One account that is not closed for each owner, code and currency; a closed one stays and a new
-- one is opened beside it (LED-003).
CREATE UNIQUE INDEX account_once ON ledger.account (code, currency, owner_ref)
    NULLS NOT DISTINCT WHERE status <> 'closed';
CREATE INDEX account_by_time ON ledger.account (opened_at, id);
CREATE INDEX account_by_owner ON ledger.account (owner_ref, opened_at, id);
SELECT kit.keep('ledger.account', 'state');

CREATE TABLE ledger.account_change (
    account_id uuid NOT NULL,
    change_no bigint GENERATED ALWAYS AS IDENTITY,
    old_status text NOT NULL
        CHECK (old_status IN ('open', 'debit_blocked', 'credit_blocked', 'blocked')),
    new_status text NOT NULL
        CHECK (new_status IN ('open', 'debit_blocked', 'credit_blocked', 'blocked', 'closed')),
    reason_code text NOT NULL CHECK (reason_code ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    changed_by text NOT NULL CHECK (changed_by ~ '^[a-z][a-z_-]{0,39}$'),
    changed_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    cause_id uuid NOT NULL,
    PRIMARY KEY (account_id, change_no)
);
COMMENT ON TABLE ledger.account_change IS 'Every change of the status of an account.';
SELECT kit.keep('ledger.account_change', 'history');

-- normal_side and lowest are copies of the account, so that the constraint below can hold.
CREATE TABLE ledger.balance (
    account_id uuid PRIMARY KEY REFERENCES ledger.account (id),
    normal_side text NOT NULL CHECK (normal_side IN ('debit', 'credit')),
    -- The lowest available balance, or empty where there is no floor.
    lowest bigint CHECK (lowest <= 0),
    booked_debit bigint NOT NULL DEFAULT 0 CHECK (booked_debit >= 0),
    booked_credit bigint NOT NULL DEFAULT 0 CHECK (booked_credit >= 0),
    held bigint NOT NULL DEFAULT 0 CHECK (held >= 0),
    last_seq bigint NOT NULL DEFAULT 0 CHECK (last_seq >= 0),
    version bigint NOT NULL DEFAULT 0,
    cause_id uuid NOT NULL,
    CONSTRAINT balance_not_below_policy CHECK (
        lowest IS NULL
        OR CASE normal_side WHEN 'debit' THEN booked_debit - booked_credit
            ELSE booked_credit - booked_debit END - held >= lowest)
) WITH (fillfactor = 70);
COMMENT ON TABLE ledger.balance IS 'The present totals of each account, without lines that still wait for the roll-up.';
SELECT kit.keep('ledger.balance', 'state');

-- What never changes, and which status can follow which (§3.1).
CREATE FUNCTION ledger.check_account_change() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.id, NEW.code, NEW.class, NEW.normal_side, NEW.currency, NEW.owner_ref, NEW.policy,
            NEW.overdraft_limit, NEW.opened_at)
        IS DISTINCT FROM (OLD.id, OLD.code, OLD.class, OLD.normal_side, OLD.currency,
            OLD.owner_ref, OLD.policy, OLD.overdraft_limit, OLD.opened_at) THEN
        RAISE EXCEPTION 'an account keeps what it was opened with'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'account_fixed';
    END IF;
    IF NOT ledger.can_follow(OLD.status, NEW.status) THEN
        RAISE EXCEPTION 'this status cannot follow'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'account_status_order';
    END IF;
    RETURN NEW;
END;
$$;

CREATE FUNCTION ledger.can_follow(old_status text, new_status text) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE old_status
        WHEN 'closed' THEN new_status = 'closed'
        WHEN 'open' THEN true
        WHEN 'blocked' THEN new_status IN ('blocked', 'open')
        ELSE new_status IN (old_status, 'open', 'blocked') END;
$$;

CREATE TRIGGER account_change BEFORE UPDATE ON ledger.account
    FOR EACH ROW EXECUTE FUNCTION ledger.check_account_change();
ALTER TABLE ledger.account ENABLE ALWAYS TRIGGER account_change;

-- Whether a line on this side may be written, by the status of the account.
CREATE FUNCTION ledger.is_blocked(status text, side text) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT status = 'blocked' OR status = side || '_blocked';
$$;

-- Opens an account, or finds the one with the same owner, code and currency.
CREATE FUNCTION ledger.open_account(
    p_id uuid, p_code text, p_class text, p_normal_side text, p_currency text, p_owner_ref text,
    p_policy text, p_overdraft_limit bigint, p_busy boolean
) RETURNS uuid
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_id uuid;
BEGIN
    LOOP
        INSERT INTO ledger.account
            (id, code, class, normal_side, currency, owner_ref, policy, overdraft_limit, busy)
        VALUES (p_id, p_code, p_class, p_normal_side, p_currency, p_owner_ref, p_policy,
            p_overdraft_limit, p_busy)
        ON CONFLICT (code, currency, owner_ref) WHERE status <> 'closed' DO NOTHING;
        IF FOUND THEN
            INSERT INTO ledger.balance (account_id, normal_side, lowest)
            VALUES (p_id, p_normal_side, CASE p_policy
                WHEN 'no_overdraft' THEN 0 WHEN 'overdraft' THEN -p_overdraft_limit END);
            RETURN p_id;
        END IF;
        SELECT a.id INTO found_id FROM ledger.account AS a
        WHERE a.code = p_code AND a.currency = p_currency
            AND a.owner_ref IS NOT DISTINCT FROM p_owner_ref AND a.status <> 'closed';
        -- Nothing is found where the other account was closed meanwhile; then try again.
        IF FOUND THEN
            RETURN found_id;
        END IF;
    END LOOP;
END;
$$;

-- Nobody else reads or changes the money or the status of this account until the end of the
-- transaction. Credits to a busy account hold only the advisory lock, so it comes first.
CREATE FUNCTION ledger.take_account(p_account uuid) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7301, uuid_hash(p_account));
    PERFORM FROM ledger.balance AS b WHERE b.account_id = p_account FOR UPDATE;
END;
$$;

CREATE FUNCTION ledger.set_status(
    p_account uuid, p_status text, p_reason text, p_by text,
    OUT outcome text, OUT old_status text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found ledger.account;
BEGIN
    PERFORM ledger.take_account(p_account);
    SELECT a.* INTO found FROM ledger.account AS a WHERE a.id = p_account;
    old_status := found.status;
    outcome := CASE
        WHEN found.id IS NULL THEN 'ACCOUNT_NOT_FOUND'
        WHEN found.status = 'closed' THEN 'ACCOUNT_CLOSED'
        WHEN found.status = p_status THEN 'SAME'
        WHEN p_status = 'closed' OR NOT ledger.can_follow(found.status, p_status) THEN 'INVALID'
        -- A block is lifted by the module that set it, one of a proof only after a full proof
        -- that has found nothing wrong with the account.
        WHEN p_status = 'open' AND found.failed_proof IS NOT NULL
            THEN CASE WHEN ledger.is_proven_again(p_account, found.failed_proof)
                THEN 'DONE' ELSE 'ACCOUNT_BLOCKED' END
        WHEN p_status = 'open' AND found.blocked_by <> p_by THEN 'ACCOUNT_BLOCKED'
        ELSE 'DONE' END;
    IF outcome = 'DONE' THEN
        PERFORM ledger.write_status(p_account, found.status, p_status, p_reason, p_by, NULL);
    END IF;
END;
$$;

CREATE FUNCTION ledger.write_status(
    p_account uuid, p_old text, p_new text, p_reason text, p_by text, p_proof bigint
) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE ledger.account AS a SET status = p_new, failed_proof = p_proof,
        blocked_by = CASE WHEN p_new NOT IN ('open', 'closed') THEN p_by END,
        closed_at = CASE WHEN p_new = 'closed'
            THEN date_trunc('milliseconds', clock_timestamp()) END
    WHERE a.id = p_account;
    INSERT INTO ledger.account_change (account_id, old_status, new_status, reason_code, changed_by)
    VALUES (p_account, p_old, p_new, p_reason, p_by);
END;
$$;

-- Closes an account without money and without a hold. Final.
CREATE FUNCTION ledger.close_account(p_account uuid, p_by text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_status text;
    empty boolean;
BEGIN
    PERFORM ledger.take_account(p_account);
    SELECT a.status INTO found_status FROM ledger.account AS a WHERE a.id = p_account;
    IF found_status IS DISTINCT FROM 'open' THEN
        RETURN CASE WHEN found_status IS NULL THEN 'ACCOUNT_NOT_FOUND'
            WHEN found_status = 'closed' THEN 'ACCOUNT_CLOSED' ELSE 'ACCOUNT_BLOCKED' END;
    END IF;
    PERFORM ledger.roll_up_account(p_account);
    SELECT b.booked_debit = b.booked_credit AND b.held = 0 INTO empty
    FROM ledger.balance AS b WHERE b.account_id = p_account;
    IF NOT empty THEN
        RETURN 'ACCOUNT_NOT_EMPTY';
    END IF;
    PERFORM ledger.write_status(p_account, 'open', 'closed', 'closed', p_by, NULL);
    RETURN 'DONE';
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON ledger.account, ledger.account_change, ledger.balance
    FROM ledger_write;
GRANT EXECUTE ON FUNCTION
    ledger.open_account(uuid, text, text, text, text, text, text, bigint, boolean),
    ledger.set_status(uuid, text, text, text), ledger.close_account(uuid, text)
    TO ledger_write;
