-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Resends of a token (PMT-034) and whether the customer was told that one is late (PMT-032).

ALTER TABLE payment.token ADD COLUMN told boolean NOT NULL DEFAULT false;
CREATE INDEX token_untold ON payment.token (purchase_id) WHERE state = 'missing' AND NOT told;

CREATE TABLE payment.resend (
    cause_id uuid NOT NULL,
    purchase_id uuid NOT NULL REFERENCES payment.purchase (id),
    key uuid NOT NULL,
    sent_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    PRIMARY KEY (purchase_id, key)
);
SELECT kit.keep('payment.resend', 'history');
CREATE INDEX resend_recent ON payment.resend (purchase_id, sent_at);

-- Counts a resend against the limit of the last 24 hours and returns what is left after it,
-- or -1 where none is left. The same request counts once. Those who ask wait for each other.
CREATE FUNCTION payment.count_resend(p_purchase uuid, p_key uuid, p_limit int) RETURNS int
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    used int;
BEGIN
    PERFORM pg_advisory_xact_lock(7388, hashtext(p_purchase::text));
    SELECT count(*) INTO used FROM payment.resend r
    WHERE r.purchase_id = p_purchase AND r.sent_at > transaction_timestamp() - interval '24 hours';
    IF EXISTS (SELECT 1 FROM payment.resend r
        WHERE r.purchase_id = p_purchase AND r.key = p_key) THEN
        RETURN greatest(p_limit - used, 0);
    END IF;
    IF used >= p_limit THEN
        RETURN -1;
    END IF;
    INSERT INTO payment.resend (purchase_id, key) VALUES (p_purchase, p_key);
    RETURN p_limit - used - 1;
END;
$$;
GRANT EXECUTE ON FUNCTION payment.count_resend(uuid, uuid, int) TO payment_write;
