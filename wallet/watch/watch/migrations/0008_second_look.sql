-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Decoys (SAF-040 to 042): known only here and to the release line. Changes of the classes S3
-- and S4 as the change stream tells them, and what was signed in the console (SAF-044, 046).
CREATE TABLE watch.decoy (
    id bigserial PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('customer', 'file', 'table', 'address', 'key', 'staff')),
    reference text NOT NULL UNIQUE,
    planted_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    removed_at timestamptz
);
CREATE INDEX decoy_active ON watch.decoy (kind, planted_at) WHERE removed_at IS NULL;

-- Each record is compared with the decoys once, apart from its intake, so that a part cannot
-- tell a decoy from a real entry by the time that an answer takes.
ALTER TABLE watch.record ADD COLUMN checked boolean NOT NULL DEFAULT false;
CREATE INDEX record_unchecked ON watch.record (stream, seq) WHERE NOT checked;

CREATE TABLE watch.change (
    id uuid PRIMARY KEY,
    class text NOT NULL CHECK (class IN ('S3', 'S4')),
    op text NOT NULL,
    content text NOT NULL,
    complete text NOT NULL,
    prepared_by text NOT NULL,
    expires_ms bigint NOT NULL,
    seen_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    objected boolean NOT NULL DEFAULT false
);
CREATE INDEX change_open ON watch.change (expires_ms) WHERE NOT objected;
CREATE INDEX change_by_person ON watch.change (prepared_by, op, seen_at);
CREATE INDEX movement_destination ON watch.movement (destination);
CREATE INDEX account_name_account ON watch.account_name (account);
CREATE INDEX original_to ON watch.original (to_hash);

CREATE TABLE watch.change_signature (
    n bigint PRIMARY KEY CHECK (n >= 1),
    change uuid NOT NULL REFERENCES watch.change (id),
    staff text NOT NULL,
    objection boolean NOT NULL,
    signature bytea NOT NULL,
    at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE (change, staff, objection)
);
INSERT INTO watch.counter VALUES ('signature', 0);

-- Numbers without gaps; the preparer approves nothing, and nothing is approved after an
-- objection.
CREATE FUNCTION watch.signature_in_order() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.n IS DISTINCT FROM (SELECT coalesce(max(n), 0) + 1 FROM watch.change_signature)
    THEN RAISE EXCEPTION 'signature numbers have no gaps' USING ERRCODE = 'check_violation';
    END IF;
    IF NOT NEW.objection AND EXISTS (SELECT 1 FROM watch.change c
        WHERE c.id = NEW.change AND (c.objected OR c.prepared_by = NEW.staff))
    THEN RAISE EXCEPTION 'this approval does not count' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER signature_in_order BEFORE INSERT ON watch.change_signature
    FOR EACH ROW EXECUTE FUNCTION watch.signature_in_order();

CREATE FUNCTION watch.objection_stays() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.objected AND NOT NEW.objected
    THEN RAISE EXCEPTION 'an objection stays' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER objection_stays BEFORE UPDATE ON watch.change
    FOR EACH ROW EXECUTE FUNCTION watch.objection_stays();

GRANT SELECT, INSERT ON watch.decoy, watch.change, watch.change_signature TO wallet_watch;
GRANT UPDATE (removed_at) ON watch.decoy TO wallet_watch;
GRANT UPDATE (checked) ON watch.record TO wallet_watch;
GRANT UPDATE (objected) ON watch.change TO wallet_watch;
GRANT USAGE ON SEQUENCE watch.decoy_id_seq TO wallet_watch;
