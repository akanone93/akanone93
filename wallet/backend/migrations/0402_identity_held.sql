-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Steps that risk holds and that are no recovery (identity.md §14; W-0022 P1 10). Two members
-- of staff who decide recoveries release or refuse such a step. A release creates nothing and
-- confirms nothing: it lifts the hold of the same step of the same person once, for a while.

CREATE TABLE identity.held_item (
    id uuid PRIMARY KEY,
    party_id uuid NOT NULL REFERENCES identity.access (party_id),
    kind text NOT NULL CHECK (kind IN ('phone', 'change')),
    subject bytea NOT NULL CHECK (octet_length(subject) = 32),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    expires_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    CHECK (expires_at <= created_at + interval '72 hours')
);
COMMENT ON TABLE identity.held_item IS 'Steps that wait for staff, as keyed hashes.';
CREATE INDEX held_item_by ON identity.held_item (party_id, kind, subject);
SELECT kit.keep('identity.held_item', 'history');

CREATE TABLE identity.held_decision (
    item_id uuid PRIMARY KEY REFERENCES identity.held_item (id),
    decider uuid NOT NULL,
    second uuid NOT NULL,
    allowed boolean NOT NULL,
    evidence bytea NOT NULL CHECK (octet_length(evidence) BETWEEN 1 AND 16384),
    decided_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    until timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    CHECK (decider <> second),
    CHECK (until <= decided_at + interval '72 hours')
);
COMMENT ON TABLE identity.held_decision IS 'What two members of staff decided, once.';
SELECT kit.keep('identity.held_decision', 'history');

CREATE TABLE identity.held_use (
    item_id uuid PRIMARY KEY REFERENCES identity.held_decision (item_id),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.held_use IS 'Releases that were used, each once.';
SELECT kit.keep('identity.held_use', 'history');

CREATE FUNCTION identity.guard_held() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_TABLE_NAME = 'held_item' THEN
        NEW.created_at := transaction_timestamp();
    ELSIF TG_TABLE_NAME = 'held_decision' THEN
        NEW.decided_at := transaction_timestamp();
        IF NOT EXISTS (SELECT FROM identity.held_item AS i
                WHERE i.id = NEW.item_id AND i.expires_at > transaction_timestamp()) THEN
            RAISE EXCEPTION 'nothing to decide' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NOT EXISTS (SELECT FROM identity.held_decision AS d WHERE d.item_id = NEW.item_id
            AND d.allowed AND d.until > transaction_timestamp()) THEN
        RAISE EXCEPTION 'no release to use' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON identity.held_item
    FOR EACH ROW EXECUTE FUNCTION identity.guard_held();
ALTER TABLE identity.held_item ENABLE ALWAYS TRIGGER guard;
CREATE TRIGGER guard BEFORE INSERT ON identity.held_decision
    FOR EACH ROW EXECUTE FUNCTION identity.guard_held();
ALTER TABLE identity.held_decision ENABLE ALWAYS TRIGGER guard;
CREATE TRIGGER guard BEFORE INSERT ON identity.held_use
    FOR EACH ROW EXECUTE FUNCTION identity.guard_held();
ALTER TABLE identity.held_use ENABLE ALWAYS TRIGGER guard;
