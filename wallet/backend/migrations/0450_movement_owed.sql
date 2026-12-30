-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Movements that a module starts on a rule or on a statement of a connector: card clearings,
-- credits during a dispute, chargebacks, and the recovery of what is owed. What the payer lacks
-- stands on `1320` (MOV-103), and only `debt_recovery` takes it from there (MOV-104).

CREATE TABLE movement.owed (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    module text NOT NULL CHECK (module IN ('cards', 'settlement')),
    -- Accounts of the institution; empty on the side where a wallet or a merchant stands.
    from_account text CHECK (from_account IN ('1110', '1330')),
    to_account text CHECK (to_account IN ('1110', '1320', '1330')),
    -- Who owes the money, or to whom a credit was given.
    owner_ref text NOT NULL CHECK (owner_ref ~ '^(pty|agt|mer|biz|grp)_[0-9a-hjkmnp-tv-z]{26}$'),
    -- The person behind this owner.
    party text NOT NULL,
    merchant_id uuid,
    original_id uuid REFERENCES movement.movement (id),
    cause_id uuid NOT NULL,
    CONSTRAINT owed_merchant_pays CHECK (merchant_id IS NULL OR from_account IS NULL)
);
SELECT kit.keep('movement.owed', 'history');
CREATE INDEX owed_original ON movement.owed (original_id) WHERE original_id IS NOT NULL;
CREATE INDEX owed_by_party ON movement.owed (party, owner_ref);

CREATE TABLE movement.owed_basis (
    quote_id uuid PRIMARY KEY REFERENCES movement.owed (quote_id),
    class text NOT NULL CHECK (class IN ('rule', 'card', 'inbound')),
    rule text CHECK (rule ~ '^[a-z0-9_]{1,40}$'),
    rule_version integer CHECK (rule_version > 0),
    inputs text CHECK (length(inputs) <= 8000),
    connector text CHECK (connector ~ '^[a-z0-9_.-]{1,40}$'),
    external_ref text CHECK (external_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    hash bytea NOT NULL CHECK (octet_length(hash) = 32),
    -- What stands on 1320, and what the wallet kept by a block or a smallest balance.
    shortfall bigint NOT NULL CHECK (shortfall >= 0),
    kept bigint NOT NULL CHECK (kept >= 0),
    cause_id uuid NOT NULL,
    CONSTRAINT owed_basis_class CHECK (
        (class = 'rule') = (rule IS NOT NULL) AND (class = 'rule') = (rule_version IS NOT NULL)
        AND (class = 'rule') = (inputs IS NOT NULL)
        AND (class <> 'rule') = (connector IS NOT NULL)
        AND (class <> 'rule') = (external_ref IS NOT NULL))
);
SELECT kit.keep('movement.owed_basis', 'history');
-- One statement carries one movement.
CREATE UNIQUE INDEX owed_statement_once ON movement.owed_basis (connector, lower(external_ref));

-- Which module may start which type, and between which accounts (movement.md §15).
CREATE FUNCTION movement.owed_fits(p_module text, p_type text, p_from text, p_to text,
    p_merchant boolean) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce((p_module = 'cards' OR (p_module = 'settlement' AND p_type = 'debt_recovery'))
        AND CASE p_type
            WHEN 'debt_recovery' THEN p_from IS NULL AND p_to = '1320'
            WHEN 'card_payment' THEN p_from IS NULL AND p_to = '1110' AND NOT p_merchant
            WHEN 'dispute_credit' THEN p_from = '1330' AND p_to IS NULL
            WHEN 'dispute_credit_back' THEN p_from IS NULL AND p_to = '1330' AND NOT p_merchant
            WHEN 'chargeback' THEN CASE WHEN p_merchant
                THEN p_from IS NULL AND (p_to IS NULL OR p_to = '1110')
                ELSE p_from = '1110' AND (p_to IS NULL OR p_to = '1330') END
        END, false)
$$;

CREATE FUNCTION movement.is_owed(p_type text) RETURNS boolean
LANGUAGE sql IMMUTABLE PARALLEL SAFE SET search_path = pg_catalog, pg_temp AS $$
    SELECT p_type IN ('debt_recovery', 'card_payment', 'dispute_credit', 'dispute_credit_back',
        'chargeback')
$$;

-- What this owner owes in this currency.
CREATE FUNCTION movement.debt_of(p_owner text, p_currency text) RETURNS bigint
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce((SELECT b.booked FROM ledger.account AS a
        CROSS JOIN LATERAL ledger.balance_now(a.id) AS b
        WHERE a.owner_ref = p_owner AND a.code = '1320' AND a.currency = p_currency
            AND a.status <> 'closed'), 0)
$$;

-- What a person owes, also as a merchant, by owner and currency (MOV-094).
CREATE FUNCTION movement.debts_of(p_party text)
RETURNS TABLE (owner_ref text, currency text, owed bigint)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT a.owner_ref, a.currency, b.booked
    FROM (SELECT p_party AS owner UNION
        SELECT o.owner_ref FROM movement.owed AS o WHERE o.party = p_party) AS w
    JOIN ledger.account AS a ON a.owner_ref = w.owner AND a.code = '1320'
    CROSS JOIN LATERAL ledger.balance_now(a.id) AS b
    WHERE b.booked <> 0
$$;

-- The accounts that pay, in the order in which they are taken: money of a merchant that is not
-- settled, its reserve, its wallet (STL-014). For any other payer its wallet alone. The recovery
-- of a debt of a merchant takes only money that is not settled.
CREATE FUNCTION movement.owed_payers(p_type text, p_currency text, p_wallet uuid,
    p_merchant_ref text)
RETURNS TABLE (place text, rank integer, available bigint)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT a.code, CASE a.code WHEN '2210' THEN 1 ELSE 2 END, greatest(b.available, 0)
    FROM ledger.account AS a CROSS JOIN LATERAL ledger.balance_now(a.id) AS b
    WHERE a.owner_ref = p_merchant_ref AND a.currency = p_currency
        AND a.code IN ('2210', '2220') AND a.status = 'open'
        AND (a.code = '2210' OR p_type = 'chargeback')
    UNION ALL
    SELECT 'wallet', 3, greatest(b.available, 0)
    FROM wallet.wallet AS w CROSS JOIN LATERAL ledger.balance_now(w.account_id) AS b
    WHERE w.id = p_wallet AND (p_merchant_ref IS NULL OR p_type = 'chargeback')
$$;

CREATE FUNCTION movement.owner_of(p_wallet uuid) RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT w.owner_ref FROM wallet.wallet AS w WHERE w.id = p_wallet
$$;

CREATE FUNCTION movement.put_owed_quote(
    p_id uuid, p_type text, p_module text, p_party text, p_wallet uuid, p_to_wallet uuid,
    p_to_party text, p_from text, p_to text, p_owner text, p_merchant uuid, p_original uuid,
    p_currency text, p_amount bigint, p_now bigint, p_expires bigint)
RETURNS bytea LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_hash bytea := sha256(convert_to(concat_ws(' ', p_id, p_type, p_module, p_wallet,
        p_to_wallet, coalesce(p_from, '-'), coalesce(p_to, '-'), p_owner,
        coalesce(p_merchant::text, '-'), coalesce(p_original::text, '-'), p_currency, p_amount),
        'UTF8'));
BEGIN
    IF NOT movement.owed_fits(p_module, p_type, p_from, p_to, p_merchant IS NOT NULL) THEN
        RAISE EXCEPTION 'this module does not start this' USING ERRCODE = 'check_violation';
    END IF;
    INSERT INTO movement.quote (id, movement_type, definition_version, party, session_id,
        device, channel, source, destination, destination_party, currency, amount, received,
        total, fee, tax, charge_codes, charge_amounts, charge_payers, approval_level,
        content_hash, created_ms, expires_ms)
    VALUES (p_id, p_type, 1, p_party, p_id, p_module, 'system', p_wallet, p_to_wallet,
        p_to_party, p_currency, p_amount, p_amount, p_amount, 0, 0, '{}', '{}', '{}', 'approve',
        v_hash, p_now, p_expires);
    INSERT INTO movement.owed (quote_id, module, from_account, to_account, owner_ref, party,
        merchant_id, original_id)
    VALUES (p_id, p_module, p_from, p_to, p_owner, p_party, p_merchant, p_original);
    RETURN v_hash;
END;
$$;

-- Stores the movement of such a quote with what it rests on. Outcomes: done, expired, unknown.
CREATE FUNCTION movement.put_owed(
    p_id uuid, p_reference text, p_quote uuid, p_module text, p_key uuid, p_class text,
    p_rule text, p_version integer, p_inputs text, p_connector text, p_ref text,
    p_text text, p_shortfall bigint, p_kept bigint, p_now bigint)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    q movement.quote%ROWTYPE;
BEGIN
    SELECT x.* INTO q FROM movement.quote AS x JOIN movement.owed AS o ON o.quote_id = x.id
        WHERE x.id = p_quote AND o.module = p_module;
    IF NOT FOUND THEN
        RETURN 'unknown';
    END IF;
    IF p_now >= q.expires_ms
        OR EXISTS (SELECT FROM movement.movement AS m WHERE m.quote_id = q.id) THEN
        RETURN 'expired';
    END IF;
    INSERT INTO movement.owed_basis (quote_id, class, rule, rule_version, inputs, connector,
        external_ref, hash, shortfall, kept)
    VALUES (q.id, p_class, p_rule, p_version, p_inputs, p_connector, p_ref,
        sha256(convert_to(p_text, 'UTF8')), p_shortfall, p_kept);
    INSERT INTO movement.movement (id, reference, movement_type, definition_version, state,
        principal, idempotency_key, request_hash, quote_id, party, device, channel, source,
        destination, destination_party, currency, amount, received, total, fee, tax,
        charge_codes, charge_amounts, charge_payers, approval_id, approval_hash, created_ms)
    VALUES (p_id, p_reference, q.movement_type, 1, 'received', 'module:' || p_module, p_key,
        q.content_hash, q.id, q.party, q.device, q.channel, q.source, q.destination,
        q.destination_party, q.currency, q.amount, q.received, q.total, 0, 0, '{}', '{}', '{}',
        p_id, q.content_hash, p_now);
    RETURN 'done';
END;
$$;

-- No movement of these types begins without its basis, in the class of its type
-- (proofs.md §13.2), and all of what goes back of one original stays within it.
CREATE FUNCTION movement.guard_owed() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    o movement.owed%ROWTYPE;
    b movement.owed_basis%ROWTYPE;
    p movement.movement%ROWTYPE;
    v_before bigint;
BEGIN
    SELECT x.* INTO o FROM movement.owed AS x WHERE x.quote_id = NEW.quote_id;
    SELECT x.* INTO b FROM movement.owed_basis AS x WHERE x.quote_id = NEW.quote_id;
    IF o.quote_id IS NULL OR b.quote_id IS NULL
        OR b.class <> (CASE NEW.movement_type WHEN 'card_payment' THEN 'card'
            WHEN 'chargeback' THEN 'inbound' ELSE 'rule' END)
        OR (b.shortfall > 0 AND NEW.movement_type IN ('debt_recovery', 'dispute_credit'))
        OR (b.shortfall > 0 AND o.from_account IS NOT NULL)
        OR b.shortfall > NEW.amount
    THEN
        RAISE EXCEPTION 'nothing says that this is owed' USING ERRCODE = 'check_violation';
    END IF;
    IF o.original_id IS NOT NULL THEN
        SELECT m.* INTO p FROM movement.movement AS m WHERE m.id = o.original_id FOR UPDATE;
        SELECT coalesce(sum(m.amount), 0) INTO v_before FROM movement.owed AS x
            JOIN movement.movement AS m ON m.quote_id = x.quote_id
            WHERE x.original_id = p.id
                AND (p.movement_type = 'dispute_credit' OR m.movement_type = NEW.movement_type);
        IF p.state IS DISTINCT FROM 'completed' OR p.currency <> NEW.currency
            OR NOT (CASE NEW.movement_type
                WHEN 'dispute_credit' THEN p.movement_type = 'card_payment'
                    AND p.source = NEW.destination
                WHEN 'dispute_credit_back' THEN p.movement_type = 'dispute_credit'
                    AND p.destination = NEW.source
                WHEN 'chargeback' THEN CASE
                    WHEN o.merchant_id IS NOT NULL THEN p.movement_type = 'merchant_payment'
                        AND p.destination = NEW.source
                        AND (o.to_account IS NOT NULL OR p.source = NEW.destination)
                    WHEN o.to_account = '1330' THEN p.movement_type = 'dispute_credit'
                        AND p.destination = NEW.destination
                    ELSE p.movement_type = 'card_payment' AND p.source = NEW.destination END
                ELSE false END)
            OR v_before + NEW.amount > p.amount
        THEN
            RAISE EXCEPTION 'more than the original, or not its own'
                USING ERRCODE = 'check_violation', CONSTRAINT = 'owed_within';
        END IF;
    ELSIF NEW.movement_type NOT IN ('debt_recovery', 'card_payment') THEN
        RAISE EXCEPTION 'nothing is named that this belongs to'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'owed_within';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_owed BEFORE INSERT ON movement.movement
    FOR EACH ROW WHEN (movement.is_owed(NEW.movement_type))
    EXECUTE FUNCTION movement.guard_owed();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER b_owed;

-- What was booked against what was said: one journal, the shortfall on 1320 and nothing else
-- there, and a later payer or a debt only once those before it are empty. Raises
-- `owed_split` where an account has moved since it was read.
CREATE FUNCTION movement.check_owed(p_id uuid) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m movement.movement%ROWTYPE;
    o movement.owed%ROWTYPE;
    b movement.owed_basis%ROWTYPE;
    v_debit bigint;
    v_credit bigint;
    v_last integer;
BEGIN
    SELECT x.* INTO m FROM movement.movement AS x WHERE x.id = p_id;
    SELECT x.* INTO o FROM movement.owed AS x WHERE x.quote_id = m.quote_id;
    SELECT x.* INTO b FROM movement.owed_basis AS x WHERE x.quote_id = m.quote_id;
    SELECT coalesce(sum(l.amount) FILTER (WHERE a.code = '1320' AND l.side = 'debit'), 0),
        coalesce(sum(l.amount) FILTER (WHERE a.code = '1320' AND l.side = 'credit'), 0),
        coalesce(max(CASE WHEN a.code = '1320' THEN 4 WHEN a.code = '2210' THEN 1
            WHEN a.code = '2220' THEN 2 ELSE 3 END) FILTER (WHERE l.side = 'debit'), 0)
    INTO v_debit, v_credit, v_last
    FROM ledger.journal AS j JOIN ledger.line AS l ON l.journal_id = j.id
        JOIN ledger.account AS a ON a.id = l.account_id
    WHERE j.movement_id = p_id;
    IF m.state <> 'completed'
        OR (SELECT count(*) <> 1 OR bool_or(j.reverses IS NOT NULL) FROM ledger.journal AS j
            WHERE j.movement_id = p_id)
        OR (SELECT sum(l.amount) FROM ledger.journal AS j
            JOIN ledger.line AS l ON l.journal_id = j.id AND l.side = 'debit'
            WHERE j.movement_id = p_id) IS DISTINCT FROM m.amount
        OR v_debit <> b.shortfall
        OR v_credit <> (CASE m.movement_type WHEN 'debt_recovery' THEN m.amount ELSE 0 END)
        OR EXISTS (SELECT FROM ledger.journal AS j
            JOIN ledger.line AS l ON l.journal_id = j.id
            JOIN ledger.account AS a ON a.id = l.account_id AND a.code IN ('1320', '1330')
            WHERE j.movement_id = p_id AND a.owner_ref IS DISTINCT FROM o.owner_ref)
    THEN
        RAISE EXCEPTION 'not booked as it is owed' USING ERRCODE = 'check_violation';
    END IF;
    IF o.from_account IS NULL AND m.movement_type <> 'debt_recovery' AND EXISTS (
        SELECT FROM movement.owed_payers(m.movement_type, m.currency, m.source,
            CASE WHEN o.merchant_id IS NOT NULL THEN o.owner_ref END) AS p
        WHERE p.rank < v_last AND p.available > CASE p.rank WHEN 3 THEN b.kept ELSE 0 END)
    THEN
        RAISE EXCEPTION 'there is more to take' USING ERRCODE = 'check_violation',
            CONSTRAINT = 'owed_split';
    END IF;
END;
$$;

CREATE FUNCTION movement.guard_owed_booked() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM movement.check_owed(NEW.id);
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER c_owed AFTER INSERT ON movement.movement
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (movement.is_owed(NEW.movement_type))
    EXECUTE FUNCTION movement.guard_owed_booked();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER c_owed;

-- Nobody confirms these either; their basis was checked when they were stored.
CREATE OR REPLACE FUNCTION movement.guard_ended() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'authorised' AND OLD.state <> 'authorised'
        AND NOT EXISTS (SELECT FROM movement.incoming AS i WHERE i.movement_id = NEW.id)
        AND NEW.movement_type <> 'reversal' AND NOT movement.is_owed(NEW.movement_type)
        AND movement.ended_of(NEW.id) IS NOT NULL
    THEN
        RAISE EXCEPTION 'a confirmer has ended, or it is not known'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON movement.owed, movement.owed_basis FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION movement.debt_of(text, text), movement.debts_of(text),
    movement.owner_of(uuid),
    movement.owed_payers(text, text, uuid, text) TO movement_read, movement_write;
GRANT EXECUTE ON FUNCTION movement.is_owed(text), movement.check_owed(uuid),
    movement.put_owed_quote(uuid, text, text, text, uuid, uuid, text, text, text, text, uuid,
        uuid, text, bigint, bigint, bigint),
    movement.put_owed(uuid, text, uuid, text, uuid, text, text, integer, text, text, text, text,
        bigint, bigint, bigint) TO movement_write;
