-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Monthly records to the credit bureau and their disputes (LND-130, LND-131), and the fact
-- sheets still to be sent after a look on USSD (LND-140).
CREATE TABLE lending.bureau_record (
    loan_id text NOT NULL REFERENCES lending.loan (id),
    period text NOT NULL CHECK (period ~ '^[0-9]{4}-(0[1-9]|1[0-2])$'),
    number integer NOT NULL CHECK (number > 0),
    borrower text NOT NULL,
    content text NOT NULL,
    content_hash text NOT NULL,
    state text NOT NULL DEFAULT 'pending'
        CHECK (state IN ('pending', 'sent', 'rejected', 'disputed', 'corrected')),
    sent_at timestamptz,
    dispute_reason_code text CHECK (dispute_reason_code ~ '^[a-z][a-z0-9_]{0,39}$'),
    due_at timestamptz,
    decided_by text CHECK (decided_by ~ '^stf_[0-9a-z]{26}$'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (loan_id, period, number)
);
-- Once per loan and period: only a correction makes another.
CREATE UNIQUE INDEX bureau_record_once ON lending.bureau_record (loan_id, period)
    WHERE state <> 'corrected';
CREATE INDEX bureau_record_pending ON lending.bureau_record (loan_id, period)
    WHERE state = 'pending';
CREATE INDEX bureau_record_disputed ON lending.bureau_record (due_at) WHERE state = 'disputed';
SELECT kit.keep('lending.bureau_record', 'state');

CREATE FUNCTION lending.guard_bureau_record() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        -- Only the borrower of the loan, and no loan confirmed as fraud (LND-094).
        IF NEW.state <> 'pending' OR NOT EXISTS (SELECT 1 FROM lending.loan AS l
                WHERE l.id = NEW.loan_id AND l.borrower = NEW.borrower
                    AND l.disbursed_on IS NOT NULL)
            OR EXISTS (SELECT 1 FROM lending.removal AS r WHERE r.loan_id = NEW.loan_id) THEN
            RAISE EXCEPTION 'no record for this loan and party' USING ERRCODE = 'WC003';
        END IF;
        NEW.content_hash := encode(sha256(convert_to(NEW.content, 'UTF8')), 'hex');
        RETURN NEW;
    END IF;
    IF (NEW.loan_id, NEW.period, NEW.number, NEW.borrower, NEW.content, NEW.content_hash)
        IS DISTINCT FROM (OLD.loan_id, OLD.period, OLD.number, OLD.borrower, OLD.content,
            OLD.content_hash)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('pending', 'sent'),
            ('pending', 'rejected'), ('rejected', 'pending'), ('sent', 'disputed'),
            ('disputed', 'corrected'), ('disputed', 'sent'))) THEN
        RAISE EXCEPTION 'a record does not change so' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'pending' AND NEW.state = 'sent' THEN
        NEW.sent_at := transaction_timestamp();
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON lending.bureau_record
    FOR EACH ROW EXECUTE FUNCTION lending.guard_bureau_record();
ALTER TABLE lending.bureau_record ENABLE ALWAYS TRIGGER guard;

CREATE TABLE lending.sheet (
    application_id text NOT NULL,
    version integer NOT NULL,
    borrower text NOT NULL,
    fact_sheet_ref text NOT NULL,
    sent boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    PRIMARY KEY (application_id, version),
    FOREIGN KEY (application_id, version) REFERENCES lending.offer
);
CREATE INDEX sheet_open ON lending.sheet (application_id, version) WHERE NOT sent;
SELECT kit.keep('lending.sheet', 'state');
