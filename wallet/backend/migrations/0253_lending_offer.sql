-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Decisions (LND-023), offers (LND-030..034) and the review of a refusal (LND-027). The
-- database holds that an offer follows an approving decision, never changes, and is accepted
-- only opened, not void and in time.

ALTER TABLE lending.application ADD COLUMN refused_at timestamptz,
    ADD COLUMN review_of text UNIQUE REFERENCES lending.application (id);

CREATE OR REPLACE FUNCTION lending.guard_application() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'started' OR NEW.version <> 1 OR NEW.saved_steps <> 0
            OR NEW.data_confirmed OR NEW.refused_at IS NOT NULL THEN
            RAISE EXCEPTION 'an application begins started' USING ERRCODE = 'WC003';
        END IF;
    ELSE
        IF (NEW.id, NEW.borrower, NEW.party_id, NEW.acting_for, NEW.product_code,
                NEW.product_version, NEW.currency, NEW.channel, NEW.language, NEW.lifetime_days,
                NEW.review_of)
            IS DISTINCT FROM (OLD.id, OLD.borrower, OLD.party_id, OLD.acting_for,
                OLD.product_code, OLD.product_version, OLD.currency, OLD.channel, OLD.language,
                OLD.lifetime_days, OLD.review_of) THEN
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
        IF OLD.state <> 'started' AND ((NEW.amount_minor, NEW.term, NEW.purpose_code,
                NEW.payout_target, NEW.answers, NEW.saved_steps)
            IS DISTINCT FROM (OLD.amount_minor, OLD.term, OLD.purpose_code, OLD.payout_target,
                OLD.answers, OLD.saved_steps)
            OR (OLD.state <> 'waiting_documents' AND NEW.document_refs <> OLD.document_refs)) THEN
            RAISE EXCEPTION 'nothing changes after the submission' USING ERRCODE = 'WC003';
        END IF;
        -- An offer ends with its own validity, the rest with the lifetime.
        IF NEW.state = 'expired' AND OLD.state <> 'offered'
            AND OLD.expires_at > transaction_timestamp() THEN
            RAISE EXCEPTION 'the application has time left' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state = 'expired' AND OLD.state = 'offered' AND EXISTS (
            SELECT 1 FROM lending.offer AS o WHERE o.application_id = OLD.id AND NOT o.void
                AND o.valid_until > transaction_timestamp()) THEN
            RAISE EXCEPTION 'the offer has time left' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state <> 'expired' AND OLD.state IN ('started', 'waiting_documents')
            AND OLD.expires_at <= transaction_timestamp() THEN
            RAISE EXCEPTION 'the application has expired' USING ERRCODE = 'WC003';
        END IF;
        NEW.version := OLD.version + 1;
        NEW.refused_at := CASE WHEN NEW.state = 'refused' AND OLD.state <> 'refused'
            THEN transaction_timestamp() ELSE OLD.refused_at END;
    END IF;
    NEW.expires_at := CASE WHEN NEW.state = 'expired' THEN OLD.expires_at
        ELSE transaction_timestamp() + make_interval(days => NEW.lifetime_days) END;
    RETURN NEW;
END;
$$;

CREATE TABLE lending.decision (
    application_id text NOT NULL REFERENCES lending.application (id),
    number integer NOT NULL CHECK (number > 0),
    application_version integer NOT NULL,
    inputs jsonb NOT NULL CHECK (octet_length(inputs::text) <= 65536),
    rule_version integer NOT NULL,
    product_version integer NOT NULL,
    score_reference text,
    result text NOT NULL CHECK (result IN ('approve', 'refer', 'refuse')),
    approved_amount bigint CHECK (approved_amount > 0),
    approved_term integer CHECK (approved_term > 0),
    reasons jsonb NOT NULL,
    decided_by text NOT NULL CHECK (decided_by = 'system' OR decided_by ~ '^stf_[0-9a-z]{26}$'),
    second_by text CHECK (second_by ~ '^stf_[0-9a-z]{26}$' AND second_by <> decided_by),
    note_ref text,
    decided_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL,
    PRIMARY KEY (application_id, number),
    UNIQUE (application_id, application_version),
    CHECK ((result = 'approve') = (approved_amount IS NOT NULL AND approved_term IS NOT NULL))
);
SELECT kit.keep('lending.decision', 'history');

CREATE TABLE lending.offer (
    application_id text NOT NULL,
    version integer NOT NULL CHECK (version > 0),
    decision_number integer NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    paid_out bigint NOT NULL CHECK (paid_out > 0 AND paid_out <= amount_minor),
    term integer NOT NULL CHECK (term > 0),
    total_cost bigint NOT NULL CHECK (total_cost >= 0),
    yearly_cost integer NOT NULL,
    cost_method text NOT NULL CHECK (cost_method IN ('effective', 'nominal')),
    penalty_text_code text NOT NULL,
    cancellation_days integer NOT NULL CHECK (cancellation_days BETWEEN 0 AND 30),
    schedule jsonb NOT NULL,
    planned_payout date NOT NULL,
    first_due_days integer NOT NULL CHECK (first_due_days BETWEEN 1 AND 90),
    content text NOT NULL CHECK (octet_length(content) <= 131072),
    contract_hash text NOT NULL,
    fact_sheet_ref text NOT NULL,
    contract_ref text NOT NULL,
    validity_days integer NOT NULL CHECK (validity_days BETWEEN 1 AND 30),
    valid_until timestamptz NOT NULL,
    opened_at timestamptz,
    accepted_at timestamptz,
    void boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    PRIMARY KEY (application_id, version),
    FOREIGN KEY (application_id, decision_number) REFERENCES lending.decision
);
CREATE UNIQUE INDEX offer_one_accepted ON lending.offer (application_id)
    WHERE accepted_at IS NOT NULL;
CREATE INDEX offer_void ON lending.offer (application_id) WHERE void;
SELECT kit.keep('lending.offer', 'state');

CREATE FUNCTION lending.guard_offer() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.opened_at IS NOT NULL OR NEW.accepted_at IS NOT NULL OR NEW.void OR NOT EXISTS (
            SELECT 1 FROM lending.decision AS d WHERE d.application_id = NEW.application_id
                AND d.number = NEW.decision_number AND d.result = 'approve'
                AND d.approved_amount = NEW.amount_minor AND d.approved_term = NEW.term) THEN
            RAISE EXCEPTION 'an offer follows an approval' USING ERRCODE = 'WC003';
        END IF;
        NEW.contract_hash := encode(sha256(convert_to(NEW.content, 'UTF8')), 'hex');
        NEW.valid_until := transaction_timestamp() + make_interval(days => NEW.validity_days);
        RETURN NEW;
    END IF;
    IF to_jsonb(NEW) - '{opened_at,accepted_at,void}'::text[]
            <> to_jsonb(OLD) - '{opened_at,accepted_at,void}'::text[]
        OR (OLD.opened_at IS NOT NULL AND NEW.opened_at IS DISTINCT FROM OLD.opened_at)
        OR (OLD.accepted_at IS NOT NULL AND (NEW.accepted_at, NEW.void)
            IS DISTINCT FROM (OLD.accepted_at, OLD.void))
        OR (OLD.void AND NOT NEW.void) THEN
        RAISE EXCEPTION 'an offer does not change so' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.accepted_at IS NULL AND NEW.accepted_at IS NOT NULL AND (NEW.opened_at IS NULL
            OR NEW.void OR NEW.valid_until <= transaction_timestamp()) THEN
        RAISE EXCEPTION 'this offer cannot be accepted' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON lending.offer
    FOR EACH ROW EXECUTE FUNCTION lending.guard_offer();
ALTER TABLE lending.offer ENABLE ALWAYS TRIGGER guard;
