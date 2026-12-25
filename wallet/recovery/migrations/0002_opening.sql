-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What has to be true before the new cell and each of its exits opens (RCV-006, QLT-035).

-- What a proven movement may have sent out, against which the outside system is compared.
CREATE TABLE recovery.exit_movement (
    movement uuid PRIMARY KEY,
    receiver text NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL
);

CREATE TABLE recovery.comparison (
    n bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    differences bigint NOT NULL CHECK (differences >= 0)
);
CREATE TABLE recovery.difference (
    comparison bigint NOT NULL REFERENCES recovery.comparison (n),
    subject text NOT NULL,
    expected text NOT NULL,
    found text NOT NULL,
    PRIMARY KEY (comparison, subject)
);

CREATE TABLE recovery.cell_open (
    one boolean PRIMARY KEY DEFAULT true CHECK (one),
    comparison bigint NOT NULL REFERENCES recovery.comparison (n)
);

-- The cell opens only on its latest comparison, without one difference and with nothing that was
-- decided and not applied.
CREATE FUNCTION recovery.cell_may_open() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.comparison IS DISTINCT FROM (SELECT max(n) FROM recovery.comparison)
        OR (SELECT differences FROM recovery.comparison WHERE n = NEW.comparison) <> 0
        OR EXISTS (SELECT FROM recovery.difference WHERE comparison = NEW.comparison)
        OR EXISTS (SELECT FROM recovery.movement WHERE decision = 'apply' AND NOT applied)
    THEN RAISE EXCEPTION 'the cell stays closed' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER cell_may_open BEFORE INSERT ON recovery.cell_open
    FOR EACH ROW EXECUTE FUNCTION recovery.cell_may_open();

-- The exits of the cell, entered at the installation. One that is not here cannot open.
CREATE TABLE recovery.exit (name text PRIMARY KEY CHECK (name ~ '^[a-z][a-z0-9_-]{0,39}$'));
CREATE TABLE recovery.exit_comparison (
    n bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    exit text NOT NULL REFERENCES recovery.exit,
    hash bytea NOT NULL CHECK (octet_length(hash) = 32),
    unexplained bigint NOT NULL CHECK (unexplained >= 0)
);
CREATE INDEX exit_comparison_latest ON recovery.exit_comparison (exit, n);
-- One person signs a comparison once, and one signature counts once.
CREATE TABLE recovery.exit_signature (
    comparison bigint NOT NULL REFERENCES recovery.exit_comparison (n),
    staff text NOT NULL CHECK (staff <> ''),
    signature bytea NOT NULL,
    PRIMARY KEY (comparison, staff),
    UNIQUE (comparison, signature)
);
CREATE TABLE recovery.exit_open (
    exit text PRIMARY KEY REFERENCES recovery.exit,
    comparison bigint NOT NULL REFERENCES recovery.exit_comparison (n)
);

-- An exit opens only in an open cell, on its latest comparison, with everything explained and
-- the signatures of two different staff over it.
CREATE FUNCTION recovery.exit_may_open() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM recovery.cell_open)
        OR NEW.comparison IS DISTINCT FROM
            (SELECT max(n) FROM recovery.exit_comparison WHERE exit = NEW.exit)
        OR (SELECT unexplained FROM recovery.exit_comparison WHERE n = NEW.comparison) <> 0
        OR (SELECT count(*) FROM recovery.exit_signature WHERE comparison = NEW.comparison) < 2
    THEN RAISE EXCEPTION 'the exit stays closed' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER exit_may_open BEFORE INSERT ON recovery.exit_open
    FOR EACH ROW EXECUTE FUNCTION recovery.exit_may_open();

GRANT SELECT, INSERT ON recovery.exit_movement, recovery.comparison, recovery.difference,
    recovery.cell_open, recovery.exit_comparison, recovery.exit_signature, recovery.exit_open
    TO wallet_recovery;
GRANT SELECT ON recovery.exit TO wallet_recovery;
