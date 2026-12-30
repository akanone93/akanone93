-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Applications (LND-010..019). The database holds the states of docs/modules/lending.md §3.1,
-- what stays fixed from the start, and that nothing is changed after the submission. Answers
-- and references to documents are sensitive.

CREATE TABLE lending.application (
    id text PRIMARY KEY CHECK (id ~ '^app_[0-9a-z]{26}$'),
    borrower text NOT NULL CHECK (borrower ~ '^pty_[0-9a-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    acting_for text CHECK (acting_for ~ '^pty_[0-9a-z]{26}$'),
    product_code text NOT NULL CHECK (product_code ~ '^[a-z][a-z0-9_]{0,39}$'),
    product_version integer NOT NULL CHECK (product_version > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount_minor bigint CHECK (amount_minor > 0),
    term integer CHECK (term > 0),
    purpose_code text CHECK (char_length(purpose_code) BETWEEN 1 AND 64),
    payout_target text CHECK (payout_target ~ '^(wal|acc|mer)_[0-9a-z]{26}$'),
    answers jsonb NOT NULL DEFAULT '[]' CHECK (octet_length(answers::text) <= 65536),
    document_refs jsonb NOT NULL DEFAULT '[]' CHECK (octet_length(document_refs::text) <= 65536),
    missing_documents jsonb NOT NULL DEFAULT '[]',
    reason_codes jsonb NOT NULL DEFAULT '[]',
    channel text NOT NULL,
    language text NOT NULL,
    saved_steps integer NOT NULL DEFAULT 0 CHECK (saved_steps BETWEEN 0 AND 7),
    data_confirmed boolean NOT NULL DEFAULT false,
    state text NOT NULL CHECK (state IN ('started', 'submitted', 'checking', 'waiting_documents',
        'review', 'offered', 'accepted', 'refused', 'withdrawn', 'expired')),
    lifetime_days integer NOT NULL CHECK (lifetime_days BETWEEN 1 AND 90),
    expires_at timestamptz NOT NULL,
    version integer NOT NULL DEFAULT 1,
    cause_id uuid NOT NULL,
    CHECK (borrower = coalesce(acting_for, party_id)),
    -- Everything is saved and confirmed before an application goes on (LND-010).
    CHECK (state IN ('started', 'withdrawn', 'expired') OR (saved_steps = 7 AND data_confirmed
        AND amount_minor IS NOT NULL AND term IS NOT NULL AND payout_target IS NOT NULL))
);
-- One open application of a product for a borrower (LND-011).
CREATE UNIQUE INDEX application_one_open ON lending.application (borrower, product_code)
    WHERE state NOT IN ('accepted', 'refused', 'withdrawn', 'expired');
CREATE INDEX application_state ON lending.application (state, id);
CREATE INDEX application_product ON lending.application (product_code, id);
CREATE INDEX application_deadline ON lending.application (expires_at);
CREATE INDEX application_lapsing ON lending.application (expires_at)
    WHERE state IN ('started', 'waiting_documents');
SELECT kit.keep('lending.application', 'state');

CREATE FUNCTION lending.guard_application() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'started' OR NEW.version <> 1 OR NEW.saved_steps <> 0
            OR NEW.data_confirmed THEN
            RAISE EXCEPTION 'an application begins started' USING ERRCODE = 'WC003';
        END IF;
    ELSE
        IF (NEW.id, NEW.borrower, NEW.party_id, NEW.acting_for, NEW.product_code,
                NEW.product_version, NEW.currency, NEW.channel, NEW.language, NEW.lifetime_days)
            IS DISTINCT FROM (OLD.id, OLD.borrower, OLD.party_id, OLD.acting_for,
                OLD.product_code, OLD.product_version, OLD.currency, OLD.channel, OLD.language,
                OLD.lifetime_days) THEN
            RAISE EXCEPTION 'what was fixed at the start stays' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('started', 'submitted'), ('submitted', 'checking'),
            ('checking', 'waiting_documents'), ('waiting_documents', 'checking'),
            ('checking', 'review'), ('review', 'waiting_documents'), ('checking', 'offered'),
            ('review', 'offered'), ('checking', 'refused'), ('review', 'refused'),
            ('offered', 'accepted'), ('started', 'withdrawn'), ('submitted', 'withdrawn'),
            ('checking', 'withdrawn'), ('waiting_documents', 'withdrawn'),
            ('review', 'withdrawn'), ('offered', 'withdrawn'), ('started', 'expired'),
            ('waiting_documents', 'expired'), ('offered', 'expired')) THEN
            RAISE EXCEPTION 'no such change of state' USING ERRCODE = 'WC003';
        END IF;
        IF OLD.state IN ('accepted', 'refused', 'withdrawn', 'expired') THEN
            RAISE EXCEPTION 'the application is closed' USING ERRCODE = 'WC003';
        END IF;
        -- The asked values change only before the submission, the documents also while
        -- they are waited for.
        IF OLD.state <> 'started' AND ((NEW.amount_minor, NEW.term, NEW.purpose_code,
                NEW.payout_target, NEW.answers, NEW.saved_steps)
            IS DISTINCT FROM (OLD.amount_minor, OLD.term, OLD.purpose_code, OLD.payout_target,
                OLD.answers, OLD.saved_steps)
            OR (OLD.state <> 'waiting_documents' AND NEW.document_refs <> OLD.document_refs)) THEN
            RAISE EXCEPTION 'nothing changes after the submission' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state = 'expired' AND OLD.expires_at > transaction_timestamp() THEN
            RAISE EXCEPTION 'the application has time left' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state <> 'expired' AND OLD.state IN ('started', 'waiting_documents')
            AND OLD.expires_at <= transaction_timestamp() THEN
            RAISE EXCEPTION 'the application has expired' USING ERRCODE = 'WC003';
        END IF;
        NEW.version := OLD.version + 1;
    END IF;
    -- Each action gives the lifetime anew; nobody else sets the end.
    NEW.expires_at := CASE WHEN NEW.state = 'expired' THEN OLD.expires_at
        ELSE transaction_timestamp() + make_interval(days => NEW.lifetime_days) END;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON lending.application
    FOR EACH ROW EXECUTE FUNCTION lending.guard_application();
ALTER TABLE lending.application ENABLE ALWAYS TRIGGER guard;

-- One message for each time documents are waited for (LND-016).
CREATE TABLE lending.notice (
    application_id text NOT NULL REFERENCES lending.application (id),
    version integer NOT NULL,
    documents jsonb NOT NULL,
    sent boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    PRIMARY KEY (application_id, version)
);
CREATE INDEX notice_open ON lending.notice (application_id, version) WHERE NOT sent;
SELECT kit.keep('lending.notice', 'state');
