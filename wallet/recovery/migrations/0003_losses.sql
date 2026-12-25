-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Money that left without a proof is a loss of the institution (RCV-008), and what was changed
-- without a proof is asked about (RCV-009).

-- The accounts of the new cell. A loss account belongs to nobody.
CREATE TABLE recovery.account (
    id uuid PRIMARY KEY,
    owner text,
    currency text NOT NULL,
    loss boolean NOT NULL DEFAULT false,
    CONSTRAINT account_loss CHECK (NOT loss OR owner IS NULL)
);

-- One proven movement explains one thing that left, on whatever exit.
CREATE TABLE recovery.claim (
    movement uuid PRIMARY KEY,
    reference text NOT NULL UNIQUE
);

CREATE TABLE recovery.loss (
    reference text PRIMARY KEY,
    loss_account uuid NOT NULL REFERENCES recovery.account,
    clearing uuid NOT NULL REFERENCES recovery.account,
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL,
    applied boolean NOT NULL DEFAULT false
);
CREATE INDEX loss_open ON recovery.loss (reference) WHERE NOT applied;

-- A loss is booked from a loss account to an account of the institution. Never to a customer.
CREATE FUNCTION recovery.loss_of_the_institution() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND (OLD.applied AND NOT NEW.applied) THEN
        RAISE EXCEPTION 'a loss stays booked' USING ERRCODE = 'check_violation';
    END IF;
    IF NOT EXISTS (SELECT FROM recovery.account WHERE id = NEW.loss_account AND loss
            AND owner IS NULL AND currency = NEW.currency)
        OR NOT EXISTS (SELECT FROM recovery.account WHERE id = NEW.clearing AND NOT loss
            AND owner IS NULL AND currency = NEW.currency)
    THEN RAISE EXCEPTION 'a loss is not booked to a customer' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER loss_of_the_institution BEFORE INSERT OR UPDATE ON recovery.loss
    FOR EACH ROW EXECUTE FUNCTION recovery.loss_of_the_institution();

-- The persons to be asked at their next sign-in.
CREATE TABLE recovery.question (
    party text NOT NULL,
    attribute text NOT NULL CHECK (attribute IN ('phone', 'pin', 'address', 'limit', 'consent')),
    PRIMARY KEY (party, attribute)
);

GRANT SELECT, INSERT ON recovery.account, recovery.claim, recovery.loss, recovery.question
    TO wallet_recovery;
GRANT UPDATE (applied) ON recovery.loss TO wallet_recovery;
