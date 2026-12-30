-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Data incidents (consent.md §2.10, §3.5), separate marketing consent for each channel group
-- (CNS-083) and the end of consents that a guardian gave (CNS-074).

ALTER TABLE consent.record ADD CONSTRAINT record_one_channel_group
    CHECK (purpose <> 'marketing' OR cardinality(scope) = 1);
DROP INDEX consent.record_given;
CREATE UNIQUE INDEX record_given ON consent.record (party_id, purpose, receiver,
    (CASE WHEN purpose = 'marketing' THEN scope[1] ELSE '' END)) WHERE state = 'given';
CREATE INDEX record_guardian ON consent.record (party_id)
    WHERE state = 'given' AND given_by <> party_id;

-- As in 0130, but the end of a record may move nearer.
CREATE OR REPLACE FUNCTION consent.guard_record() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    free text[] := ARRAY['state', 'ended_at', 'end_reason', 'last_used_at', 'kind', 'cause_id',
        'expires_at'];
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'given' OR NEW.last_used_at IS NOT NULL
            OR abs(extract(epoch FROM NEW.given_at - clock_timestamp())) > 60 THEN
            RAISE EXCEPTION 'a record begins given, now' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (to_jsonb(NEW) - free) <> (to_jsonb(OLD) - free)
        OR (NEW.expires_at IS DISTINCT FROM OLD.expires_at AND (OLD.state <> 'given'
            OR NEW.expires_at IS NULL OR NEW.expires_at > OLD.expires_at))
        OR (OLD.state <> 'given' AND (NEW.state, NEW.ended_at, NEW.end_reason)
                IS DISTINCT FROM (OLD.state, OLD.ended_at, OLD.end_reason)) THEN
        RAISE EXCEPTION 'a record keeps what it says' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

-- As in 0130; a channel group of marketing has its own record.
CREATE OR REPLACE FUNCTION consent.give(
    p_id text, p_party text, p_given_by text, p_purpose text, p_text_id text, p_version text,
    p_language text, p_method text, p_proof bytea, p_proof_hash bytea, p_ref text, p_channel text, p_device text, p_receiver text, p_scope text[],
    p_lifetime_ms bigint,
    OUT outcome text, OUT record text, OUT expired text
) LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_at timestamptz := date_trunc('milliseconds', clock_timestamp());
    old consent.record;
    made consent.record;
    gone consent.record;
BEGIN
    -- Before every other lock: the closing of the account takes this one first as well.
    IF consent.account_closed(p_party) THEN
        outcome := 'CLOSED';
        RETURN;
    END IF;
    PERFORM pg_advisory_xact_lock(7380,
        hashtext(p_party || ' ' || p_purpose || ' ' || p_receiver));
    SELECT * INTO gone FROM consent.expire(p_party, p_purpose, p_receiver);
    IF gone.id IS NOT NULL THEN
        expired := consent.record_json(gone);
    END IF;
    SELECT * INTO old FROM consent.record AS r WHERE r.party_id = p_party
        AND r.purpose = p_purpose AND r.receiver = p_receiver AND r.state = 'given'
        AND (p_purpose <> 'marketing' OR r.scope = p_scope) FOR UPDATE;
    IF old.id IS NOT NULL AND (old.given_by, old.text_id, old.text_version, old.language,
            old.method, old.scope)
        = (p_given_by, p_text_id, p_version, p_language, p_method, p_scope) THEN
        outcome := 'SAME';
        record := consent.record_json(old);
        RETURN;
    END IF;
    IF EXISTS (SELECT FROM consent.record AS r
        WHERE (p_method = 'approval' AND r.approval_id = p_ref) OR r.proof_hash = p_proof_hash) THEN
        outcome := 'USED';
        RETURN;
    END IF;
    UPDATE consent.record AS r SET state = 'replaced', ended_at = now_at, end_reason = 'replaced'
    WHERE r.id = old.id;
    INSERT INTO consent.record (id, party_id, given_by, purpose, text_id, text_version,
        language, method, proof, proof_hash, approval_id, agent_id, channel, device_id,
        receiver, scope, given_at, expires_at)
    VALUES (p_id, p_party, p_given_by, p_purpose, p_text_id, p_version, p_language, p_method,
        p_proof, p_proof_hash,
        CASE p_method WHEN 'approval' THEN p_ref END,
        CASE p_method WHEN 'agent_assisted' THEN p_ref END, p_channel, p_device, p_receiver, p_scope,
        now_at, now_at + p_lifetime_ms * interval '1 millisecond')
    RETURNING * INTO made;
    outcome := 'NEW';
    record := consent.record_json(made);
END;
$$;

CREATE TABLE consent.incident (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    found_at timestamptz NOT NULL,
    categories text[] NOT NULL,
    persons_count bigint CHECK (persons_count >= 0),
    description bytea NOT NULL,
    measures bytea,
    class text NOT NULL CHECK (class IN ('I1', 'I2', 'I3', 'I4')),
    filter bytea,
    authority_deadline_at timestamptz NOT NULL CHECK (authority_deadline_at > found_at),
    authority_notified_at timestamptz,
    customer_text_id text,
    no_notice_reason bytea,
    -- False while the steps of the country pack are not known: the incident cannot be closed.
    steps_known boolean NOT NULL,
    state text NOT NULL DEFAULT 'open'
        CHECK (state IN ('open', 'assessed', 'notified', 'closed')),
    version bigint NOT NULL DEFAULT 1,
    CHECK (state = 'open' OR (persons_count IS NOT NULL AND measures IS NOT NULL
        AND cardinality(categories) > 0)),
    CHECK (state <> 'notified' OR authority_notified_at IS NOT NULL),
    CHECK (state <> 'closed' OR authority_notified_at IS NOT NULL
        OR no_notice_reason IS NOT NULL)
);
CREATE INDEX incident_list ON consent.incident (state, id);
SELECT kit.keep('consent.incident', 'state');

CREATE TABLE consent.incident_step (
    cause_id uuid NOT NULL,
    incident_id uuid NOT NULL REFERENCES consent.incident,
    receiver text NOT NULL CHECK (receiver ~ '^[a-z][a-z0-9_.]{0,63}$'),
    form text NOT NULL CHECK (form ~ '^[a-z][a-z0-9_.]{0,63}$'),
    due_at timestamptz NOT NULL,
    without_delay boolean NOT NULL,
    sent_at timestamptz,
    receipt bytea,
    PRIMARY KEY (incident_id, receiver, form),
    CHECK ((sent_at IS NULL) = (receipt IS NULL))
);
SELECT kit.keep('consent.incident_step', 'state');

-- CNS-082: the persons concerned, sealed.
CREATE TABLE consent.affected (
    cause_id uuid NOT NULL,
    incident_id uuid PRIMARY KEY REFERENCES consent.incident,
    parties bytea NOT NULL
);
SELECT kit.keep('consent.affected', 'history');

CREATE FUNCTION consent.guard_incident() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_TABLE_NAME = 'incident_step' THEN
        IF TG_OP = 'UPDATE' AND (OLD.sent_at IS NOT NULL
            OR (NEW.incident_id, NEW.receiver, NEW.form, NEW.due_at, NEW.without_delay)
            IS DISTINCT FROM (OLD.incident_id, OLD.receiver, OLD.form, OLD.due_at,
                OLD.without_delay)) THEN
            RAISE EXCEPTION 'a step keeps what it says' USING ERRCODE = 'WC003';
        END IF;
    ELSIF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' THEN
            RAISE EXCEPTION 'an incident begins open' USING ERRCODE = 'WC003';
        END IF;
    ELSE
        IF (NEW.id, NEW.found_at, NEW.authority_deadline_at)
            IS DISTINCT FROM (OLD.id, OLD.found_at, OLD.authority_deadline_at)
            OR OLD.state = 'closed'
            OR (OLD.authority_notified_at IS NOT NULL
                AND NEW.authority_notified_at IS DISTINCT FROM OLD.authority_notified_at)
            OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('open', 'assessed'),
                ('assessed', 'notified'), ('assessed', 'closed'), ('notified', 'closed'))) THEN
            RAISE EXCEPTION 'a change that the incident does not know' USING ERRCODE = 'WC003';
        END IF;
        -- CNS-085: not closed while a step is open or the steps are not known.
        IF NEW.state = 'closed' AND (NOT NEW.steps_known OR EXISTS (SELECT FROM
            consent.incident_step AS s WHERE s.incident_id = NEW.id AND s.sent_at IS NULL)) THEN
            RAISE EXCEPTION 'a step is open' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON consent.incident
    FOR EACH ROW EXECUTE FUNCTION consent.guard_incident();
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON consent.incident_step
    FOR EACH ROW EXECUTE FUNCTION consent.guard_incident();

-- CNS-085: hours from the finding, months as the calendar counts them (a month ends on the
-- same day of the next month, or on its last day), or the moment the caller has worked out
-- from the business days. An unknown moment is now due.
CREATE FUNCTION consent.open_steps(p_incident uuid, p_steps jsonb)
RETURNS TABLE (receiver text, form text, due_at timestamptz)
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO consent.incident_step AS s (incident_id, receiver, form, due_at, without_delay)
    SELECT i.id, e ->> 'receiver', e ->> 'form',
        CASE e ->> 'kind'
            WHEN 'hours' THEN i.found_at + (e ->> 'count')::integer * interval '1 hour'
            WHEN 'months' THEN ((i.found_at AT TIME ZONE 'UTC')
                + make_interval(months => (e ->> 'count')::integer)) AT TIME ZONE 'UTC'
            WHEN 'at' THEN (e ->> 'at')::timestamptz
            ELSE i.found_at
        END,
        e ->> 'kind' = 'without_delay'
    FROM consent.incident AS i, jsonb_array_elements(p_steps) AS e
    WHERE i.id = p_incident
    ON CONFLICT DO NOTHING
    RETURNING s.receiver, s.form, s.due_at;
$$;

CREATE FUNCTION consent.incident_json(i consent.incident) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', i.id,
        'foundAt', consent.instant(i.found_at), 'categories', to_jsonb(i.categories),
        'personsCount', i.persons_count::text,
        'authorityDeadlineAt', consent.instant(i.authority_deadline_at),
        'authorityNotifiedAt', consent.instant(i.authority_notified_at),
        'customerTextId', i.customer_text_id, 'incidentClass', i.class,
        'state', 'CONSENT_INCIDENT_STATE_' || upper(i.state), 'etag', i.version::text,
        'steps', (SELECT coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
                'receiver', s.receiver, 'form', s.form, 'dueAt', consent.instant(s.due_at),
                'withoutDelay', s.without_delay, 'sentAt', consent.instant(s.sent_at)))
            ORDER BY s.due_at, s.receiver, s.form), '[]')
            FROM consent.incident_step AS s WHERE s.incident_id = i.id)))::text;
$$;

-- CNS-074: the consents that a guardian gave for these parties end after the grace.
CREATE FUNCTION consent.grown(p_parties text[], p_grace_ms bigint) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE consent.record AS r
    SET expires_at = least(r.expires_at,
        clock_timestamp() + p_grace_ms * interval '1 millisecond')
    WHERE r.id IN (SELECT d.id FROM consent.record AS d
        WHERE d.party_id = ANY (p_parties) AND d.state = 'given' AND d.given_by <> d.party_id
            AND (d.expires_at IS NULL
                OR d.expires_at > clock_timestamp() + p_grace_ms * interval '1 millisecond')
        ORDER BY d.id FOR UPDATE);
$$;

GRANT EXECUTE ON FUNCTION consent.incident_json(consent.incident) TO consent_write, consent_read;
GRANT EXECUTE ON FUNCTION consent.open_steps(uuid, jsonb), consent.grown(text[], bigint)
    TO consent_write;
