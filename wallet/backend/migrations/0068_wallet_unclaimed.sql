-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Unclaimed money (WAL-064 to WAL-067; wallets.md §3.3, §15.3). One item holds the money of one
-- wallet. Every step locks the wallets and then the item, so of reactivation, claim and
-- hand-over exactly one wins. A state that says that money has moved is set only with the
-- journal of the ledger that moved exactly this amount, and one journal serves one step once.

-- The signed lists for the authority.
CREATE TABLE wallet.hand_over_list (
    id uuid PRIMARY KEY,
    authority_ref text NOT NULL,
    first_by text NOT NULL,
    second_by text NOT NULL,
    cause_id uuid NOT NULL,
    CONSTRAINT hand_over_two_staff CHECK (first_by <> second_by)
);
SELECT kit.keep('wallet.hand_over_list', 'history');

-- States: due (published, the money is still in the wallet), withdrawn (never booked), kept,
-- claimed, releasing (on a signed list), sending (booked to the authority, not yet completed),
-- handed_over, paid.
CREATE TABLE wallet.unclaimed (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    wallet_id uuid NOT NULL REFERENCES wallet.wallet (id),
    party_id text NOT NULL,
    currency text NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    state text NOT NULL CHECK (state IN ('due', 'withdrawn', 'kept', 'claimed', 'releasing',
        'sending', 'handed_over', 'paid')),
    attempt integer NOT NULL DEFAULT 1,
    kept_on date,
    movement_in uuid UNIQUE,
    movement_out uuid UNIQUE,
    journal_in uuid UNIQUE,
    journal_out uuid UNIQUE,
    receiver uuid REFERENCES wallet.wallet (id),
    claimed_at timestamptz,
    claimed_by text,
    documents text[],
    decided_by text,
    second_by text,
    owner_back_on date,
    handed_over_on date,
    authority_ref text,
    list_id uuid REFERENCES wallet.hand_over_list (id),
    cause text NOT NULL DEFAULT 'dormancy'
        CHECK (cause IN ('dormancy', 'return_to_closed_wallet')),
    cause_id uuid NOT NULL,
    CONSTRAINT unclaimed_claim_is_whole CHECK ((claimed_at IS NULL) = (claimed_by IS NULL)
        AND (claimed_at IS NULL) = (receiver IS NULL)
        AND (state <> 'claimed' OR claimed_at IS NOT NULL)),
    -- Somebody else than the owner: documents and two staff (WAL-065).
    CONSTRAINT unclaimed_other_is_proven CHECK (claimed_by IS NULL
        OR claimed_by = party_id AND decided_by IS NULL
        OR coalesce(cardinality(documents) > 0 AND decided_by <> second_by, false)),
    CONSTRAINT unclaimed_paid_has_journal CHECK (state <> 'paid'
        OR (movement_out IS NOT NULL AND journal_out IS NOT NULL)),
    CONSTRAINT unclaimed_sent_is_listed CHECK (state NOT IN ('releasing', 'sending',
        'handed_over') OR list_id IS NOT NULL),
    CONSTRAINT unclaimed_handed_has_day CHECK ((state = 'handed_over')
        = (handed_over_on IS NOT NULL))
);
CREATE UNIQUE INDEX unclaimed_one_of_a_wallet ON wallet.unclaimed (wallet_id)
    WHERE state NOT IN ('paid', 'withdrawn') AND owner_back_on IS NULL AND cause = 'dormancy';
CREATE INDEX unclaimed_by_wallet ON wallet.unclaimed (wallet_id, id);
CREATE INDEX unclaimed_by_party ON wallet.unclaimed (party_id, id);
CREATE INDEX unclaimed_by_state ON wallet.unclaimed (state, id);
CREATE INDEX unclaimed_by_list ON wallet.unclaimed (list_id) WHERE list_id IS NOT NULL;
CREATE INDEX unclaimed_in_2600 ON wallet.unclaimed (currency)
    WHERE state IN ('kept', 'claimed', 'releasing');
SELECT kit.keep('wallet.unclaimed', 'state');

-- What an item is of stays; `paid` and `withdrawn` are final; a state follows only its own.
CREATE FUNCTION wallet.guard_unclaimed() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state IN ('paid', 'withdrawn')
        OR (NEW.id, NEW.wallet_id, NEW.party_id, NEW.currency, NEW.amount)
            IS DISTINCT FROM (OLD.id, OLD.wallet_id, OLD.party_id, OLD.currency, OLD.amount)
        OR NEW.state <> OLD.state AND NOT (CASE OLD.state
            WHEN 'due' THEN NEW.state IN ('kept', 'withdrawn')
            WHEN 'kept' THEN NEW.state IN ('claimed', 'releasing')
            WHEN 'claimed' THEN NEW.state IN ('paid', 'kept')
            WHEN 'releasing' THEN NEW.state IN ('sending', 'kept')
            WHEN 'sending' THEN NEW.state IN ('handed_over', 'kept')
            WHEN 'handed_over' THEN NEW.state IN ('kept', 'claimed') END)
    THEN
        RAISE EXCEPTION 'this state cannot follow' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER unclaimed_guard BEFORE UPDATE ON wallet.unclaimed
    FOR EACH ROW EXECUTE FUNCTION wallet.guard_unclaimed();
ALTER TABLE wallet.unclaimed ENABLE ALWAYS TRIGGER unclaimed_guard;

-- Every journal that brought money back to `2600`, once for ever.
CREATE TABLE wallet.unclaimed_return (
    journal_id uuid PRIMARY KEY,
    item_id uuid NOT NULL REFERENCES wallet.unclaimed (id),
    movement_id uuid NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('wallet.unclaimed_return', 'history');

-- What stands in `2600` less what the items say stands there: zero unless something is lost.
CREATE FUNCTION wallet.unclaimed_gap(p_currency text) RETURNS bigint
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT (coalesce((SELECT sum(n.booked) FROM ledger.account AS a
            CROSS JOIN LATERAL ledger.balance_now(a.id) AS n
            WHERE a.code = '2600' AND a.currency = p_currency AND a.owner_ref IS NULL), 0)
        - coalesce((SELECT sum(u.amount) FROM wallet.unclaimed AS u
            WHERE u.currency = p_currency AND u.state IN ('kept', 'claimed', 'releasing')), 0))
        ::bigint;
$$;

-- Creates the items of the wallets that have been dormant for `wallet.unclaimedAfter`: of
-- persons who live, with money, no hold and no block on outgoing money (WAL-064).
CREATE FUNCTION wallet.sweep_unclaimed(p_years integer, p_most integer)
RETURNS TABLE (item uuid, wallet uuid, currency text, amount bigint)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    until date;
    picked uuid[];
BEGIN
    IF p_years NOT BETWEEN 1 AND 30 THEN
        RAISE EXCEPTION 'outside the range' USING ERRCODE = 'check_violation';
    END IF;
    until := (current_date - make_interval(years => p_years))::date;
    picked := ARRAY(SELECT a.wallet_id FROM wallet.activity AS a
        JOIN wallet.wallet AS w ON w.id = a.wallet_id
        CROSS JOIN LATERAL ledger.balance_now(w.account_id) AS n
        WHERE a.dormant_on <= until AND w.state = 'active' AND w.owner_ref LIKE 'pty\_%'
            AND n.booked > 0 AND n.held = 0
            AND NOT EXISTS (SELECT FROM wallet.unclaimed AS u WHERE u.wallet_id = w.id
                AND u.state NOT IN ('paid', 'withdrawn') AND u.owner_back_on IS NULL)
            AND NOT EXISTS (SELECT FROM wallet.gone AS g WHERE g.party_id = w.owner_ref)
            AND NOT EXISTS (SELECT FROM wallet.restriction AS r WHERE r.wallet_id = w.id
                AND r.state = 'active' AND r.side IN ('outgoing', 'both', 'amount')
                AND (r.ends_at IS NULL OR r.ends_at > clock_timestamp()))
        ORDER BY a.dormant_on, a.wallet_id LIMIT p_most);
    PERFORM FROM wallet.wallet AS w WHERE w.id = ANY (picked) ORDER BY w.id FOR UPDATE;
    RETURN QUERY
    INSERT INTO wallet.unclaimed (wallet_id, party_id, currency, amount, state)
    SELECT w.id, w.owner_ref, w.currency, n.booked, 'due' FROM wallet.wallet AS w
        JOIN wallet.activity AS a ON a.wallet_id = w.id
        CROSS JOIN LATERAL ledger.balance_now(w.account_id) AS n
        WHERE w.id = ANY (picked) AND w.state = 'active' AND a.dormant_on <= until
            AND n.booked > 0 AND n.held = 0
        ORDER BY w.id
    ON CONFLICT DO NOTHING
    RETURNING id, wallet_id, currency, amount;
END;
$$;

-- Locks the wallets of an item and then the item.
CREATE FUNCTION wallet.lock_unclaimed(p_item uuid, p_other uuid)
RETURNS SETOF wallet.unclaimed
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM wallet.wallet AS w WHERE w.id IN (
            SELECT u.wallet_id FROM wallet.unclaimed AS u WHERE u.id = p_item
            UNION SELECT u.receiver FROM wallet.unclaimed AS u WHERE u.id = p_item
            UNION SELECT p_other)
        ORDER BY w.id FOR UPDATE;
    RETURN QUERY SELECT u.* FROM wallet.unclaimed AS u WHERE u.id = p_item FOR UPDATE;
END;
$$;

-- Whether this wallet may receive a claim of this person in this currency.
CREATE FUNCTION wallet.may_receive(p_wallet uuid, p_party text, p_currency text) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM wallet.wallet AS w WHERE w.id = p_wallet
            AND w.owner_ref = p_party AND w.currency = p_currency AND w.kind = 'customer'
            AND w.state = 'active')
        AND NOT EXISTS (SELECT FROM wallet.gone AS g WHERE g.party_id = p_party)
        AND NOT EXISTS (SELECT FROM wallet.restriction AS r WHERE r.wallet_id = p_wallet
            AND r.state = 'active' AND r.side IN ('incoming', 'both')
            AND r.starts_at <= clock_timestamp()
            AND (r.ends_at IS NULL OR r.ends_at > clock_timestamp()));
$$;

-- A claim: of the owner alone, or of somebody else with documents and two staff (WAL-065). A
-- claim on money that the authority holds is noted and waits for the authority. Outcomes: done,
-- repeat, not_found, not_proven, taken (another step has won), receiver.
CREATE FUNCTION wallet.claim_unclaimed(p_item uuid, p_receiver uuid, p_claimant text,
    p_decided text, p_second text, p_documents text[])
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    u wallet.unclaimed;
BEGIN
    SELECT x.* INTO u FROM wallet.lock_unclaimed(p_item, p_receiver) AS x;
    IF u.id IS NULL OR u.state IN ('due', 'withdrawn')
        OR p_decided IS NULL AND p_claimant <> u.party_id
    THEN
        RETURN 'not_found';
    END IF;
    IF p_decided IS NOT NULL AND (p_second IS NULL OR p_second = p_decided
        OR coalesce(cardinality(p_documents), 0) = 0)
    THEN
        RETURN 'not_proven';
    END IF;
    IF u.claimed_at IS NOT NULL THEN
        RETURN CASE WHEN u.claimed_by = p_claimant AND u.receiver = p_receiver
            THEN 'repeat' ELSE 'taken' END;
    END IF;
    IF u.state NOT IN ('kept', 'handed_over') THEN
        RETURN 'taken';
    END IF;
    IF NOT wallet.may_receive(p_receiver, p_claimant, u.currency) THEN
        RETURN 'receiver';
    END IF;
    UPDATE wallet.unclaimed AS x SET receiver = p_receiver, claimed_by = p_claimant,
        claimed_at = date_trunc('milliseconds', clock_timestamp()),
        documents = p_documents, decided_by = p_decided, second_by = p_second,
        state = CASE WHEN x.state = 'kept' THEN 'claimed' ELSE x.state END
    WHERE x.id = p_item;
    RETURN 'done';
END;
$$;

-- A list for the authority, signed by two staff; all of its items or none (WAL-067). Each item
-- is kept, unclaimed since, old enough and large enough. Outcomes: done, not_found, taken.
CREATE FUNCTION wallet.release_hand_over(p_list uuid, p_items uuid[], p_authority text,
    p_first text, p_second text, p_wait_days integer, p_currencies text[], p_smallest bigint[])
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    wanted integer;
    found integer;
BEGIN
    SELECT count(DISTINCT i) INTO wanted FROM unnest(p_items) AS i;
    PERFORM FROM wallet.wallet AS w WHERE w.id IN (
            SELECT u.wallet_id FROM wallet.unclaimed AS u WHERE u.id = ANY (p_items))
        ORDER BY w.id FOR UPDATE;
    PERFORM FROM wallet.unclaimed AS u WHERE u.id = ANY (p_items) ORDER BY u.id FOR UPDATE;
    SELECT count(*) INTO found FROM wallet.unclaimed AS u
        WHERE u.id = ANY (p_items) AND u.state NOT IN ('due', 'withdrawn');
    IF found <> wanted OR wanted = 0 THEN
        RETURN 'not_found';
    END IF;
    SELECT count(*) INTO found FROM wallet.unclaimed AS u
        LEFT JOIN wallet.activity AS a ON a.wallet_id = u.wallet_id
        WHERE u.id = ANY (p_items) AND u.state = 'kept' AND u.owner_back_on IS NULL
            AND (u.cause <> 'dormancy' OR a.dormant_on IS NOT NULL) AND u.kept_on <= current_date - p_wait_days
            AND u.amount >= coalesce((SELECT s.smallest
                FROM unnest(p_currencies, p_smallest) AS s(currency, smallest)
                WHERE s.currency = u.currency), 0);
    IF found <> wanted THEN
        RETURN 'taken';
    END IF;
    INSERT INTO wallet.hand_over_list (id, authority_ref, first_by, second_by)
        VALUES (p_list, p_authority, p_first, p_second);
    UPDATE wallet.unclaimed SET state = 'releasing', list_id = p_list,
        authority_ref = p_authority WHERE id = ANY (p_items);
    RETURN 'done';
END;
$$;

-- What must be booked for an item now (§15.3): the account that is debited, the account or
-- ledger code that is credited, and the key of this booking, the same for ever. Outcomes: book,
-- booked (already), nothing, withdrawn (the wallet no longer qualifies), receiver.
CREATE FUNCTION wallet.prepare_unclaimed(p_item uuid,
    OUT word text, OUT step text, OUT debit uuid, OUT credit uuid, OUT currency text,
    OUT amount bigint, OUT key text, OUT movement uuid, OUT wallet uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    u wallet.unclaimed;
    w wallet.wallet%ROWTYPE;
BEGIN
    SELECT x.* INTO u FROM wallet.lock_unclaimed(p_item, NULL) AS x;
    IF u.id IS NULL THEN
        word := 'nothing';
        RETURN;
    END IF;
    SELECT x.* INTO w FROM wallet.wallet AS x WHERE x.id = u.wallet_id;
    currency := u.currency;
    amount := u.amount;
    wallet := u.wallet_id;
    IF u.state = 'due' THEN
        IF w.state <> 'active' OR NOT EXISTS (SELECT FROM wallet.activity AS a
                WHERE a.wallet_id = w.id AND a.dormant_on IS NOT NULL)
            OR EXISTS (SELECT FROM wallet.gone AS g WHERE g.party_id = u.party_id)
            OR EXISTS (SELECT FROM wallet.restriction AS r WHERE r.wallet_id = w.id
                AND r.state = 'active' AND r.side IN ('outgoing', 'both', 'amount')
                AND (r.ends_at IS NULL OR r.ends_at > clock_timestamp()))
            OR NOT EXISTS (SELECT FROM ledger.balance_now(w.account_id) AS n
                WHERE n.available >= u.amount)
        THEN
            UPDATE wallet.unclaimed AS x SET state = 'withdrawn' WHERE x.id = p_item;
            word := 'withdrawn';
            RETURN;
        END IF;
        step := 'in';
        debit := w.account_id;
    ELSIF u.state = 'claimed' THEN
        IF NOT wallet.may_receive(u.receiver, u.claimed_by, u.currency) THEN
            word := 'receiver';
            RETURN;
        END IF;
        step := 'claim';
        SELECT x.account_id INTO credit FROM wallet.wallet AS x WHERE x.id = u.receiver;
    ELSIF u.state = 'releasing' THEN
        step := 'hand';
    ELSE
        word := CASE WHEN u.state IN ('kept', 'paid', 'sending') THEN 'booked' ELSE 'nothing' END;
        movement := CASE WHEN u.state = 'kept' THEN u.movement_in ELSE u.movement_out END;
        RETURN;
    END IF;
    -- The item, the step and the attempt. The digits of the ID are written as letters: a code
    -- with many digits in a row is refused as a possible telephone or account number.
    key := 'u' || translate(replace(p_item::text, '-', ''), '0123456789', 'ghijklmnop') || '.'
        || left(step, 1) || u.attempt;
    word := 'book';
END;
$$;

-- Moves the item on after the ledger has booked: only for a journal of this movement with
-- exactly the two lines of the step. A journal that does not fit refuses the whole transaction.
CREATE FUNCTION wallet.booked_unclaimed(p_item uuid, p_journal uuid, p_movement uuid)
RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    u wallet.unclaimed;
    from_account uuid;
    to_account uuid;
    to_code text;
    from_code text;
BEGIN
    SELECT x.* INTO u FROM wallet.lock_unclaimed(p_item, NULL) AS x;
    IF u.state = 'due' THEN
        SELECT w.account_id INTO from_account FROM wallet.wallet AS w WHERE w.id = u.wallet_id;
        to_code := '2600';
    ELSIF u.state = 'claimed' THEN
        from_code := '2600';
        SELECT w.account_id INTO to_account FROM wallet.wallet AS w WHERE w.id = u.receiver;
    ELSIF u.state = 'releasing' THEN
        from_code := '2600';
        to_code := '2420';
    END IF;
    IF NOT EXISTS (SELECT FROM ledger.journal AS j WHERE j.id = p_journal
            AND j.movement_id = p_movement AND j.kind = 'dormancy_transfer'
            AND j.line_count = 2 AND j.reverses IS NULL)
        OR (SELECT count(*) FROM ledger.line AS l JOIN ledger.account AS a ON a.id = l.account_id
            WHERE l.journal_id = p_journal AND l.amount = u.amount AND l.currency = u.currency
                AND CASE l.side
                    WHEN 'debit' THEN coalesce(a.id = from_account,
                        a.code = from_code AND a.owner_ref IS NULL, false)
                    ELSE coalesce(a.id = to_account,
                        a.code = to_code AND a.owner_ref IS NULL, false) END) <> 2
    THEN
        RAISE EXCEPTION 'the journal does not fit' USING ERRCODE = 'check_violation';
    END IF;
    IF u.state = 'due' THEN
        UPDATE wallet.unclaimed SET state = 'kept', kept_on = current_date,
            movement_in = p_movement, journal_in = p_journal WHERE id = p_item;
    ELSIF u.state = 'claimed' THEN
        UPDATE wallet.unclaimed SET state = 'paid', movement_out = p_movement,
            journal_out = p_journal WHERE id = p_item;
        -- An accepted claim that is paid back wakes the wallet that receives it (§3.1).
        UPDATE wallet.activity SET dormant_on = NULL, acted_on = current_date
            WHERE wallet_id = u.receiver;
    ELSE
        UPDATE wallet.unclaimed SET state = 'sending', movement_out = p_movement,
            journal_out = p_journal WHERE id = p_item;
    END IF;
END;
$$;

-- The movement of a claim was refused or has failed and nothing was booked: the money is kept
-- as before and the next payment has another key. Also for an item of a list not yet booked.
-- Outcomes: done, nothing (the payment is booked or was never ordered).
CREATE FUNCTION wallet.failed_unclaimed(p_item uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    u wallet.unclaimed;
BEGIN
    SELECT x.* INTO u FROM wallet.lock_unclaimed(p_item, NULL) AS x;
    IF u.state IS NULL OR u.state NOT IN ('claimed', 'releasing') THEN
        RETURN 'nothing';
    END IF;
    UPDATE wallet.unclaimed SET state = 'kept', attempt = attempt + 1, receiver = NULL,
        claimed_at = NULL, claimed_by = NULL, documents = NULL, decided_by = NULL,
        second_by = NULL, list_id = NULL, authority_ref = NULL WHERE id = p_item;
    RETURN 'done';
END;
$$;

-- The payment to the authority is completed; only then the item is handed over (WAL-067).
CREATE FUNCTION wallet.completed_hand_over(p_item uuid, p_movement uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    u wallet.unclaimed;
BEGIN
    SELECT x.* INTO u FROM wallet.lock_unclaimed(p_item, NULL) AS x;
    IF u.movement_out IS DISTINCT FROM p_movement OR u.state NOT IN ('sending', 'handed_over')
    THEN
        RETURN 'nothing';
    END IF;
    UPDATE wallet.unclaimed SET state = 'handed_over', handed_over_on = current_date
        WHERE id = p_item AND state = 'sending';
    RETURN 'done';
END;
$$;

-- The money is in `2600` again: the payment to the authority has failed and its journal is
-- reversed, or the authority has paid back after a claim, with a journal of this movement that
-- credits `2600` with exactly the amount. Outcomes: done, nothing.
CREATE FUNCTION wallet.returned_unclaimed(p_item uuid, p_journal uuid, p_movement uuid)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    u wallet.unclaimed;
BEGIN
    SELECT x.* INTO u FROM wallet.lock_unclaimed(p_item, NULL) AS x;
    IF u.state IS NULL OR u.state NOT IN ('sending', 'handed_over')
        OR u.state = 'handed_over' AND u.claimed_at IS NULL
        OR EXISTS (SELECT FROM wallet.unclaimed AS x
            WHERE x.journal_in = p_journal OR x.journal_out = p_journal)
        OR EXISTS (SELECT FROM wallet.unclaimed_return AS x WHERE x.journal_id = p_journal)
        OR NOT EXISTS (SELECT FROM ledger.journal AS j WHERE j.id = p_journal
            AND j.movement_id = p_movement
            AND (u.state = 'handed_over' OR j.reverses = u.journal_out))
        OR NOT EXISTS (SELECT FROM ledger.line AS l JOIN ledger.account AS a
            ON a.id = l.account_id WHERE l.journal_id = p_journal AND l.side = 'credit'
                AND a.code = '2600' AND a.owner_ref IS NULL AND l.amount = u.amount
                AND l.currency = u.currency)
    THEN
        RETURN 'nothing';
    END IF;
    INSERT INTO wallet.unclaimed_return (journal_id, item_id, movement_id)
        VALUES (p_journal, p_item, p_movement);
    IF u.state = 'sending' THEN
        UPDATE wallet.unclaimed SET state = 'kept', attempt = attempt + 1, journal_out = NULL,
            movement_out = NULL, list_id = NULL, authority_ref = NULL, receiver = NULL, claimed_at = NULL,
            claimed_by = NULL, documents = NULL, decided_by = NULL, second_by = NULL
            WHERE id = p_item;
    ELSE
        UPDATE wallet.unclaimed SET state = 'claimed', journal_out = NULL, movement_out = NULL,
            handed_over_on = NULL, attempt = attempt + 1 WHERE id = p_item;
    END IF;
    RETURN 'done';
END;
$$;

-- As before, and: while kept money of the wallet is on its way out or back nothing is woken
-- (outcome taken); kept money stays claimable but is no longer handed over (WAL-066).
CREATE OR REPLACE FUNCTION wallet.reactivate(p_wallet uuid, p_party text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM wallet.wallet AS w WHERE w.id = p_wallet AND w.owner_ref = p_party
        AND w.state = 'active' AND NOT EXISTS (SELECT FROM wallet.gone AS g
            WHERE g.party_id = p_party) FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'not_found';
    END IF;
    IF EXISTS (SELECT FROM wallet.unclaimed AS u WHERE u.wallet_id = p_wallet
        AND u.state IN ('claimed', 'releasing', 'sending'))
    THEN
        RETURN 'taken';
    END IF;
    UPDATE wallet.unclaimed SET state = 'withdrawn'
        WHERE wallet_id = p_wallet AND state = 'due';
    UPDATE wallet.unclaimed SET owner_back_on = current_date
        WHERE wallet_id = p_wallet AND state IN ('kept', 'handed_over') AND owner_back_on IS NULL;
    UPDATE wallet.activity SET dormant_on = NULL, acted_on = current_date
        WHERE wallet_id = p_wallet AND dormant_on IS NOT NULL;
    IF FOUND THEN
        UPDATE wallet.wallet SET etag = etag + 1 WHERE id = p_wallet;
    END IF;
    RETURN 'done';
END;
$$;

-- Money that came back for a closed wallet of a person stands in `2600` and becomes an item
-- (WAL-083): only for a journal of this movement that is none of the unclaimed money and
-- credits `2600` once in the currency of the wallet. Outcomes: done, before, nothing.
CREATE FUNCTION wallet.returned_to_closed(p_wallet uuid, p_journal uuid, p_movement uuid,
    OUT word text, OUT item uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    w wallet.wallet%ROWTYPE;
    units bigint[];
BEGIN
    word := 'nothing';
    SELECT x.* INTO w FROM wallet.wallet AS x WHERE x.id = p_wallet FOR UPDATE;
    IF NOT FOUND OR w.state <> 'closed' OR left(w.owner_ref, 4) <> 'pty_' THEN
        RETURN;
    END IF;
    SELECT u.id INTO item FROM wallet.unclaimed AS u
        WHERE u.journal_in = p_journal AND u.wallet_id = p_wallet AND u.movement_in = p_movement
            AND u.cause = 'return_to_closed_wallet';
    IF item IS NOT NULL THEN
        word := 'before';
        RETURN;
    END IF;
    SELECT array_agg(l.amount) INTO units FROM ledger.journal AS j
        JOIN ledger.line AS l ON l.journal_id = j.id AND l.side = 'credit'
            AND l.currency = w.currency
        JOIN ledger.account AS a ON a.id = l.account_id AND a.code = '2600'
            AND a.owner_ref IS NULL
        WHERE j.id = p_journal AND j.movement_id = p_movement AND j.reverses IS NULL
            AND j.kind <> 'dormancy_transfer';
    IF coalesce(cardinality(units), 0) <> 1
        OR EXISTS (SELECT FROM wallet.unclaimed AS u
            WHERE u.journal_in = p_journal OR u.journal_out = p_journal)
        OR EXISTS (SELECT FROM wallet.unclaimed_return AS x WHERE x.journal_id = p_journal)
    THEN
        RETURN;
    END IF;
    INSERT INTO wallet.unclaimed (wallet_id, party_id, currency, amount, state, kept_on,
            movement_in, journal_in, cause)
        VALUES (p_wallet, w.owner_ref, w.currency, units[1], 'kept', current_date,
            p_movement, p_journal, 'return_to_closed_wallet')
        RETURNING id INTO item;
    word := 'done';
END;
$$;

REVOKE INSERT, UPDATE, DELETE
    ON wallet.unclaimed, wallet.hand_over_list, wallet.unclaimed_return FROM wallet_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA wallet FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    wallet.unclaimed_gap(text), wallet.sweep_unclaimed(integer, integer),
    wallet.claim_unclaimed(uuid, uuid, text, text, text, text[]),
    wallet.release_hand_over(uuid, uuid[], text, text, text, integer, text[], bigint[]),
    wallet.prepare_unclaimed(uuid), wallet.booked_unclaimed(uuid, uuid, uuid),
    wallet.failed_unclaimed(uuid), wallet.completed_hand_over(uuid, uuid),
    wallet.returned_unclaimed(uuid, uuid, uuid), wallet.returned_to_closed(uuid, uuid, uuid)
    TO wallet_write;
