-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Warnings before a payment and the answers to them (TRS-040 to TRS-047).

-- One row per quote and warning: shown once, answered once.
CREATE TABLE trust.warning_answer (
    cause_id uuid NOT NULL,
    quote_id uuid NOT NULL,
    warning text NOT NULL CHECK (warning IN ('fake_bank_employee', 'fake_police',
        'remote_access', 'investment', 'family_emergency', 'job_or_prize', 'romance',
        'marketplace_goods', 'wrong_transfer', 'unusual_payment')),
    party_id uuid NOT NULL,
    quote_until timestamptz NOT NULL,
    shown_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    -- trust.warningPause at the time it was shown; 3 s is the least it may be.
    pause_seconds integer NOT NULL CHECK (pause_seconds BETWEEN 3 AND 60),
    left_at timestamptz,
    answer text CHECK (answer IN ('stopped', 'told_by_someone', 'goes_on')),
    answered_at timestamptz,
    language text,
    text_version text,
    channel text,
    pass_hash bytea CHECK (octet_length(pass_hash) = 32),
    -- When risk had taken the answer.
    recorded_at timestamptz,
    PRIMARY KEY (quote_id, warning),
    CHECK ((answer IS NULL) = (answered_at IS NULL)),
    CHECK (answer IS NULL OR (language IS NOT NULL AND text_version IS NOT NULL
        AND channel IS NOT NULL AND pass_hash IS NOT NULL)),
    CHECK (recorded_at IS NULL OR answer IS NOT NULL));
CREATE INDEX warning_answer_party ON trust.warning_answer (party_id, shown_at);
CREATE INDEX warning_answer_shown ON trust.warning_answer (shown_at);
SELECT kit.keep('trust.warning_answer', 'state');

CREATE FUNCTION trust.guard_warning() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.answer IS NOT NULL THEN
            RAISE EXCEPTION 'a warning is shown before it is answered' USING ERRCODE = 'WC003';
        END IF;
        NEW.shown_at := transaction_timestamp();
        RETURN NEW;
    END IF;
    IF (NEW.quote_id, NEW.warning, NEW.party_id, NEW.quote_until, NEW.shown_at, NEW.pause_seconds)
        IS DISTINCT FROM (OLD.quote_id, OLD.warning, OLD.party_id, OLD.quote_until, OLD.shown_at,
        OLD.pause_seconds) THEN
        RAISE EXCEPTION 'what was shown stays' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.answer IS NOT NULL AND (NEW.answer, NEW.answered_at, NEW.language, NEW.text_version,
        NEW.channel) IS DISTINCT FROM (OLD.answer, OLD.answered_at, OLD.language,
        OLD.text_version, OLD.channel) THEN
        RAISE EXCEPTION 'an answer is final' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.recorded_at IS NOT NULL AND (NEW.pass_hash, NEW.recorded_at)
        IS DISTINCT FROM (OLD.pass_hash, OLD.recorded_at) THEN
        RAISE EXCEPTION 'an answer is final' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.answer IS NULL AND NEW.answer IS NOT NULL THEN
        NEW.answered_at := transaction_timestamp();
        IF transaction_timestamp() >= OLD.quote_until THEN
            RAISE EXCEPTION 'the quote is over' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.answer = 'goes_on' AND transaction_timestamp()
            < OLD.shown_at + make_interval(secs => OLD.pause_seconds) THEN
            RAISE EXCEPTION 'too early to go on' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_warning BEFORE INSERT OR UPDATE ON trust.warning_answer
    FOR EACH ROW EXECUTE FUNCTION trust.guard_warning();

-- Days on which staff were told that warnings are too common (TRS-045).
CREATE TABLE trust.warning_told (
    cause_id uuid NOT NULL,
    day date PRIMARY KEY DEFAULT current_date);
SELECT kit.keep('trust.warning_told', 'history');
