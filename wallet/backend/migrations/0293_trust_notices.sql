-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Notices about current frauds (TRS-070, TRS-071): two members of staff, an end, at most
-- trust.noticeMax at a time. The texts are written by staff and name no person.

CREATE TABLE trust.fraud_notice (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    state text NOT NULL DEFAULT 'active' CHECK (state IN ('draft', 'active', 'over')),
    warnings text[] NOT NULL CHECK (warnings <@ ARRAY['fake_bank_employee', 'fake_police',
        'remote_access', 'investment', 'family_emergency', 'job_or_prize', 'romance',
        'marketplace_goods', 'wrong_transfer', 'unusual_payment']),
    starts_at timestamptz NOT NULL,
    until_at timestamptz NOT NULL,
    published_by uuid NOT NULL,
    second_by uuid NOT NULL,
    -- trust.noticeMax at the time of publishing.
    most smallint NOT NULL CHECK (most BETWEEN 1 AND 5),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    ended_by uuid,
    ended_at timestamptz,
    CHECK (published_by <> second_by),
    CHECK (until_at > starts_at AND until_at - starts_at <= interval '90 days'),
    CHECK ((state = 'over') = (ended_at IS NOT NULL)));
CREATE INDEX fraud_notice_open ON trust.fraud_notice (until_at) WHERE state <> 'over';
SELECT kit.keep('trust.fraud_notice', 'state');

CREATE TABLE trust.notice_text (
    cause_id uuid NOT NULL,
    notice_id uuid NOT NULL REFERENCES trust.fraud_notice,
    language text NOT NULL,
    title text NOT NULL CHECK (btrim(title) <> ''),
    body text NOT NULL CHECK (btrim(body) <> ''
        AND cardinality(regexp_split_to_array(btrim(body, E' \n\r'), '\s+')) <= 60),
    PRIMARY KEY (notice_id, language));
SELECT kit.keep('trust.notice_text', 'history');

CREATE FUNCTION trust.guard_notice() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        PERFORM pg_advisory_xact_lock(7604, 0);
        NEW.created_at := transaction_timestamp();
        IF NEW.state <> 'active' OR NEW.until_at <= transaction_timestamp() THEN
            RAISE EXCEPTION 'a notice begins active with its end ahead' USING ERRCODE = 'WC003';
        END IF;
        IF (SELECT count(*) FROM trust.fraud_notice AS n
                WHERE n.state <> 'over' AND n.until_at > transaction_timestamp()) >= NEW.most THEN
            RAISE EXCEPTION 'too many notices' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.state = 'over' OR NEW.state <> 'over'
        OR (NEW.id, NEW.warnings, NEW.starts_at, NEW.until_at, NEW.published_by, NEW.second_by,
            NEW.most, NEW.created_at) IS DISTINCT FROM (OLD.id, OLD.warnings, OLD.starts_at,
            OLD.until_at, OLD.published_by, OLD.second_by, OLD.most, OLD.created_at) THEN
        RAISE EXCEPTION 'a notice only ends' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_notice BEFORE INSERT OR UPDATE ON trust.fraud_notice
    FOR EACH ROW EXECUTE FUNCTION trust.guard_notice();

-- What the two signed cannot be added to later.
CREATE FUNCTION trust.guard_notice_text() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM trust.fraud_notice AS n
            WHERE n.id = NEW.notice_id AND n.created_at = transaction_timestamp()) THEN
        RAISE EXCEPTION 'the texts stand with the notice' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_notice_text BEFORE INSERT ON trust.notice_text
    FOR EACH ROW EXECUTE FUNCTION trust.guard_notice_text();
