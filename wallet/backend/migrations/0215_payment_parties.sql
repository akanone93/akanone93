-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Parties that are not `active` (PMT-048), and the catalogue version that a payment was
-- prepared with (PMT-001).

CREATE TABLE payment.stopped_party (
    cause_id uuid NOT NULL,
    party_id text PRIMARY KEY CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    stopped boolean NOT NULL,
    changed_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('payment.stopped_party', 'state');

ALTER TABLE payment.purchase ADD catalogue_version integer REFERENCES payment.catalogue (version);
CREATE INDEX purchase_version ON payment.purchase (catalogue_version);

-- The database takes the version from the biller, whoever writes; it stays.
CREATE FUNCTION payment.stamp_version() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        SELECT b.version INTO NEW.catalogue_version FROM payment.biller b
            WHERE b.id = NEW.biller_id;
    ELSIF NEW.catalogue_version IS DISTINCT FROM OLD.catalogue_version THEN
        RAISE EXCEPTION 'what was asked for stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER stamp BEFORE INSERT OR UPDATE ON payment.purchase
    FOR EACH ROW EXECUTE FUNCTION payment.stamp_version();
