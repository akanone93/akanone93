-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A request of the network is paid by `instant_out` to the account that it names (TRF-066):
-- the keyed hash of that account is kept with the request, and only a payee with that hash
-- pays it. No account number is stored.
CREATE TABLE transfer.network_account (
    cause_id uuid NOT NULL,
    request_id text PRIMARY KEY REFERENCES transfer.money_request (id),
    value_hash bytea NOT NULL CHECK (octet_length(value_hash) = 32)
);
SELECT kit.keep('transfer.network_account', 'history');

-- Whether this quote pays this request, for the request as it stands.
CREATE FUNCTION transfer.pays_request(r transfer.money_request, p_quote text) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM transfer.prepared p
        JOIN transfer.payee y ON y.id = p.payee_id
        WHERE p.quote_id = p_quote AND transfer.may_pay(r, p.party_id)
            AND p.currency = r.currency AND (r.amount IS NULL OR p.amount = r.amount)
            AND CASE WHEN r.origin = 'network' THEN p.movement_type = 'instant_out'
                AND EXISTS (SELECT 1 FROM transfer.network_account n
                    WHERE n.request_id = r.id AND n.value_hash = y.value_hash)
            ELSE coalesce(y.target_wallet_id = r.requester_wallet_id, false) END)
$$;
REVOKE EXECUTE ON FUNCTION transfer.pays_request(transfer.money_request, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION transfer.pays_request(transfer.money_request, text)
    TO transfer_write;

CREATE OR REPLACE FUNCTION transfer.guard_request_quote() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM transfer.money_request r
        WHERE r.id = NEW.request_id AND r.state = 'open'
            AND r.expires_at > transaction_timestamp()
            AND transfer.pays_request(r, NEW.quote_id)) THEN
        RAISE EXCEPTION 'the quote does not pay this request' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION transfer.hold_request(p_id text, p_quote text, p_expires timestamptz)
RETURNS text LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r transfer.money_request;
BEGIN
    SELECT * INTO r FROM transfer.money_request WHERE id = p_id FOR UPDATE;
    IF NOT FOUND OR r.state <> 'open' OR r.expires_at <= transaction_timestamp() THEN
        RETURN 'closed';
    END IF;
    IF r.live_quote_id = p_quote THEN
        RETURN 'held';
    END IF;
    IF r.movement_id IS NOT NULL OR (r.live_quote_id IS NOT NULL
        AND r.live_quote_expires_at > transaction_timestamp()) THEN
        RETURN 'busy';
    END IF;
    IF NOT transfer.pays_request(r, p_quote) THEN
        RETURN 'other';
    END IF;
    INSERT INTO transfer.request_quote (quote_id, request_id) VALUES (p_quote, p_id);
    UPDATE transfer.money_request SET live_quote_id = p_quote,
        live_quote_expires_at = p_expires WHERE id = p_id;
    RETURN 'held';
END;
$$;

CREATE OR REPLACE FUNCTION transfer.add_network_request(p jsonb, p_day bigint) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    n transfer.money_request := jsonb_populate_record(NULL::transfer.money_request, p);
BEGIN
    PERFORM pg_advisory_xact_lock(7527, hashtext(n.payer_party_id));
    IF EXISTS (SELECT 1 FROM transfer.money_request
            WHERE network_request_ref = n.network_request_ref) THEN
        RETURN 'known';
    END IF;
    IF (SELECT count(*) FROM transfer.money_request WHERE payer_party_id = n.payer_party_id
            AND origin = 'network'
            AND created_at > transaction_timestamp() - interval '1 day') >= p_day THEN
        RETURN 'limit';
    END IF;
    INSERT INTO transfer.money_request (id, origin, payer_party_id, payer_ref,
        network_request_ref, amount, currency, note_ref, expires_at)
    VALUES (n.id, 'network', n.payer_party_id, n.payer_ref, n.network_request_ref, n.amount,
        n.currency, n.note_ref,
        transaction_timestamp() + make_interval(secs => (p ->> 'lifetime')::integer))
    ON CONFLICT DO NOTHING;
    -- Another payer's report with this reference was first.
    IF NOT FOUND THEN
        RETURN 'known';
    END IF;
    INSERT INTO transfer.network_account (request_id, value_hash)
    VALUES (n.id, decode(p ->> 'value_hash', 'hex'));
    RETURN 'stored';
END;
$$;
