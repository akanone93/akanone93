-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.

SELECT kit.add_module('onboarding');
SELECT kit.add_part('onboarding', '{onboarding}', '{}');

CREATE TABLE onboarding.journey (
    cause_id uuid NOT NULL,
    code text NOT NULL CHECK (code ~ '^[A-Za-z0-9_.-]{1,64}$'),
    version integer NOT NULL CHECK (version > 0),
    country text NOT NULL, kind text NOT NULL, target_level text NOT NULL,
    steps text NOT NULL,
    effective_from date NOT NULL,
    created_by text NOT NULL,
    PRIMARY KEY (code, version)
);
CREATE INDEX journey_of ON onboarding.journey (country, kind, target_level, effective_from);
SELECT kit.keep('onboarding.journey', 'history');

CREATE TABLE onboarding.application (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('new_customer', 'upgrade')),
    party_id text,
    phone bytea,
    phone_hash bytea,
    phone_masked text,
    device text,
    country text NOT NULL,
    target_level text NOT NULL,
    journey_code text NOT NULL,
    journey_version integer NOT NULL,
    state text NOT NULL CHECK (state IN ('started', 'collecting', 'checking', 'review',
        'approved', 'completed', 'refused', 'abandoned', 'expired')),
    reason text,
    channel text NOT NULL CHECK (channel IN ('app', 'ussd', 'ops')),
    screening text CHECK (screening IN ('clear', 'unclear')),
    two_person boolean NOT NULL DEFAULT false,
    identity_hash bytea,
    token_hash bytea,
    pin_set boolean NOT NULL DEFAULT false,
    device_registered boolean NOT NULL DEFAULT false,
    decided_by text,
    wallet_ref text,
    level_before text,
    level_set boolean NOT NULL DEFAULT false,
    review_due_at timestamptz,
    queued boolean NOT NULL DEFAULT false,
    purged boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    updated_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    expires_at timestamptz NOT NULL,
    version integer NOT NULL DEFAULT 1,
    -- Nobody is approved without an answer of the screening; an unclear one needs a person.
    CONSTRAINT screened CHECK (state NOT IN ('approved', 'completed')
        OR coalesce(screening = 'clear', false)
        OR coalesce(screening = 'unclear' AND decided_by IS NOT NULL, false)),
    CONSTRAINT wallet_after_approval CHECK (wallet_ref IS NULL
        OR state IN ('approved', 'completed')),
    CONSTRAINT level_before_completion CHECK (state <> 'completed' OR level_set)
);
-- One open application for a number and kind, also for two requests at once.
CREATE UNIQUE INDEX one_open ON onboarding.application (phone_hash, kind)
    WHERE state NOT IN ('completed', 'refused', 'abandoned', 'expired');
-- One identity is approved once.
CREATE UNIQUE INDEX one_identity ON onboarding.application (identity_hash)
    WHERE state IN ('approved', 'completed') AND kind = 'new_customer';
CREATE UNIQUE INDEX one_upgrade ON onboarding.application (party_id)
    WHERE kind = 'upgrade' AND state NOT IN ('completed', 'refused', 'abandoned', 'expired');
CREATE INDEX application_state ON onboarding.application (state, id);
CREATE INDEX application_token ON onboarding.application (token_hash);
CREATE INDEX application_party ON onboarding.application (party_id);
SELECT kit.keep('onboarding.application', 'state');

CREATE FUNCTION onboarding.guard_application() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'started' OR NEW.screening IS NOT NULL OR NEW.decided_by IS NOT NULL THEN
            RAISE EXCEPTION 'an application begins started' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
        ('started', 'collecting'), ('started', 'abandoned'), ('started', 'expired'),
        ('collecting', 'checking'), ('collecting', 'abandoned'), ('collecting', 'expired'),
        ('checking', 'collecting'), ('checking', 'review'), ('checking', 'approved'),
        ('checking', 'refused'), ('review', 'collecting'), ('review', 'approved'),
        ('review', 'refused'), ('approved', 'completed'), ('approved', 'expired')) THEN
        RAISE EXCEPTION 'this change of state is not drawn' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'review' AND ((NEW.state IN ('approved', 'refused') AND NEW.decided_by IS NULL)
        OR (NEW.state = 'review' AND NEW.two_person <> OLD.two_person)) THEN
        RAISE EXCEPTION 'a review is ended by a person' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.kind <> OLD.kind OR NEW.target_level <> OLD.target_level
        OR NEW.journey_code <> OLD.journey_code OR NEW.journey_version <> OLD.journey_version
        OR (OLD.party_id IS NOT NULL AND NEW.party_id IS DISTINCT FROM OLD.party_id
            AND NOT NEW.purged)
        OR (OLD.level_before IS NOT NULL AND NEW.level_before IS DISTINCT FROM OLD.level_before)
        OR (OLD.wallet_ref IS NOT NULL AND NEW.wallet_ref IS DISTINCT FROM OLD.wallet_ref) THEN
        RAISE EXCEPTION 'this column does not change' USING ERRCODE = 'WC003';
    END IF;
    NEW.version := OLD.version + 1;
    NEW.updated_at := date_trunc('milliseconds', clock_timestamp());
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_application BEFORE INSERT OR UPDATE ON onboarding.application
    FOR EACH ROW EXECUTE FUNCTION onboarding.guard_application();

CREATE TABLE onboarding.step (
    cause_id uuid NOT NULL,
    application_id uuid NOT NULL REFERENCES onboarding.application,
    code text NOT NULL,
    status text NOT NULL CHECK (status IN ('open', 'done', 'failed', 'waiting', 'skipped')),
    data bytea,
    done_at timestamptz,
    valid_until timestamptz,
    PRIMARY KEY (application_id, code)
);
SELECT kit.keep('onboarding.step', 'state');

CREATE TABLE onboarding.phone_code (
    cause_id uuid NOT NULL,
    application_id uuid NOT NULL REFERENCES onboarding.application,
    device text NOT NULL,
    code_hash bytea NOT NULL,
    expires_at timestamptz NOT NULL,
    tries integer NOT NULL DEFAULT 0,
    used boolean NOT NULL DEFAULT false,
    PRIMARY KEY (application_id, device)
);
SELECT kit.keep('onboarding.phone_code', 'state');

-- A code that was tried or used cannot become fresh again; only another code can.
CREATE FUNCTION onboarding.guard_code() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.code_hash = OLD.code_hash AND (NEW.tries < OLD.tries OR (OLD.used AND NOT NEW.used)
        OR NEW.expires_at > OLD.expires_at) THEN
        RAISE EXCEPTION 'a code is not renewed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_code BEFORE UPDATE ON onboarding.phone_code
    FOR EACH ROW EXECUTE FUNCTION onboarding.guard_code();

CREATE TABLE onboarding.attempt (
    cause_id uuid NOT NULL,
    key bytea NOT NULL,
    day date NOT NULL,
    kind text NOT NULL,
    count integer NOT NULL CHECK (count >= 0),
    passed integer NOT NULL DEFAULT 0 CHECK (passed >= 0 AND passed <= count),
    PRIMARY KEY (key, day, kind)
);
SELECT kit.keep('onboarding.attempt', 'state');

CREATE FUNCTION onboarding.guard_attempt() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.count < OLD.count OR NEW.passed < OLD.passed THEN
        RAISE EXCEPTION 'a counter only grows' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_attempt BEFORE UPDATE ON onboarding.attempt
    FOR EACH ROW EXECUTE FUNCTION onboarding.guard_attempt();

-- Adds one to the counter unless what has not passed has reached the limit.
CREATE FUNCTION onboarding.count_attempt(p_key bytea, p_day date, p_kind text, p_max integer)
RETURNS boolean
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH done AS (
        INSERT INTO onboarding.attempt AS a (key, day, kind, count)
        VALUES (p_key, p_day, p_kind, 1)
        ON CONFLICT (key, day, kind) DO UPDATE SET count = a.count + 1
        WHERE a.count - a.passed < p_max
        RETURNING 1)
    SELECT EXISTS (SELECT 1 FROM done);
$$;

CREATE TABLE onboarding.answer (
    cause_id uuid NOT NULL,
    caller text NOT NULL CHECK (caller ~ '^[A-Za-z0-9_.: -]{1,100}$'),
    operation text NOT NULL CHECK (operation ~ '^[A-Za-z]{1,40}$'),
    key uuid NOT NULL,
    -- A keyed hash of the request and the sealed answer: nothing personal stands here in clear.
    content bytea NOT NULL CHECK (length(content) = 32),
    answer bytea NOT NULL,
    answered_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('onboarding.answer', 'history');

-- Nobody else uses this key until the end of the transaction.
CREATE FUNCTION onboarding.take_key(
    p_caller text, p_operation text, p_key uuid, p_content bytea,
    OUT outcome text, OUT first_answer bytea
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found onboarding.answer;
BEGIN
    PERFORM pg_advisory_xact_lock(7390, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM onboarding.answer AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;

CREATE TABLE onboarding.verification (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    application_id uuid NOT NULL REFERENCES onboarding.application,
    step text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('register', 'document', 'face', 'screening')),
    result text NOT NULL CHECK (result IN ('requested', 'passed', 'failed', 'unclear',
        'not_available')),
    reasons text,
    differences bytea,
    requested_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    asked_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    finished_at timestamptz
);
-- The same step sent twice at once makes one call.
CREATE UNIQUE INDEX one_pending ON onboarding.verification (application_id, step)
    WHERE result = 'requested';
CREATE INDEX verification_of ON onboarding.verification (application_id, step, requested_at);
CREATE INDEX verification_due ON onboarding.verification (result, asked_at);
SELECT kit.keep('onboarding.verification', 'state');

CREATE FUNCTION onboarding.guard_verification() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.result <> 'requested' THEN
            RAISE EXCEPTION 'a verification begins requested' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.result <> OLD.result AND (OLD.result IN ('passed', 'failed', 'unclear')
        OR NEW.result = 'requested') THEN
        RAISE EXCEPTION 'a finished verification is final' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_verification BEFORE INSERT OR UPDATE ON onboarding.verification
    FOR EACH ROW EXECUTE FUNCTION onboarding.guard_verification();

CREATE TABLE onboarding.upload_part (
    cause_id uuid NOT NULL,
    application_id uuid NOT NULL REFERENCES onboarding.application,
    step text NOT NULL,
    position integer NOT NULL CHECK (position BETWEEN 0 AND 255),
    head text,
    content bytea,
    PRIMARY KEY (application_id, step, position)
);
SELECT kit.keep('onboarding.upload_part', 'state');

CREATE TABLE onboarding.document (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    application_id uuid NOT NULL REFERENCES onboarding.application,
    step text NOT NULL,
    kind text NOT NULL,
    media text NOT NULL,
    object_ref text NOT NULL,
    hash bytea NOT NULL,
    captured_by text NOT NULL CHECK (captured_by IN ('applicant', 'agent', 'staff')),
    delete_after date NOT NULL,
    captured_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    deleted boolean NOT NULL DEFAULT false
);
CREATE INDEX document_of ON onboarding.document (application_id, step);
CREATE INDEX document_due ON onboarding.document (delete_after) WHERE NOT deleted;
SELECT kit.keep('onboarding.document', 'state');

CREATE TABLE onboarding.image_view (
    cause_id uuid NOT NULL,
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    document_id uuid NOT NULL REFERENCES onboarding.document,
    staff text NOT NULL,
    reason text NOT NULL CHECK (length(reason) > 0),
    viewed_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp())
);
CREATE INDEX image_view_of ON onboarding.image_view (document_id);
SELECT kit.keep('onboarding.image_view', 'history');

CREATE TABLE onboarding.decision (
    cause_id uuid NOT NULL,
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    application_id uuid NOT NULL REFERENCES onboarding.application,
    staff text NOT NULL,
    second_staff text CHECK (second_staff <> staff),
    decision text NOT NULL CHECK (decision IN ('approve', 'refuse', 'further_step')),
    reason text NOT NULL CHECK (length(reason) > 0)
);
CREATE INDEX decision_of ON onboarding.decision (application_id);
SELECT kit.keep('onboarding.decision', 'history');

-- Serialises the approvals of one identity; true if another application holds it.
CREATE FUNCTION onboarding.claim_identity(p_hash bytea, p_application uuid) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7391, hashtext(encode(p_hash, 'hex')));
    RETURN EXISTS (SELECT 1 FROM onboarding.application AS a
        WHERE a.identity_hash = p_hash AND a.state IN ('approved', 'completed')
        AND a.kind = 'new_customer' AND a.id <> p_application);
END;
$$;

-- A code is compared once for each try, and only one comparison can succeed.
CREATE FUNCTION onboarding.use_code(p_application uuid, p_device text, p_hash bytea,
    p_max integer) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    same boolean;
BEGIN
    UPDATE onboarding.phone_code AS c SET tries = c.tries + 1, used = c.code_hash = p_hash
    WHERE c.application_id = p_application AND c.device = p_device AND NOT c.used
        AND c.expires_at > transaction_timestamp() AND c.tries < p_max
    RETURNING c.code_hash = p_hash INTO same;
    IF same IS NULL AND NOT EXISTS (SELECT 1 FROM onboarding.phone_code AS c
        WHERE c.application_id = p_application AND c.device = p_device) THEN
        RETURN 'none';
    END IF;
    RETURN CASE WHEN same THEN 'ok' ELSE 'wrong' END;
END;
$$;

GRANT EXECUTE ON FUNCTION onboarding.take_key(text, text, uuid, bytea),
    onboarding.claim_identity(bytea, uuid), onboarding.use_code(uuid, text, bytea, integer),
    onboarding.count_attempt(bytea, date, text, integer) TO onboarding_write;
