-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Deletion of the account and its certificate (consent.md §2.8, CNS-050 to 054). Nothing is
-- recorded as deleted before the account is closed, nor while a hold is on the party, nor, at
-- the end, before every legal period has passed.

CREATE TABLE consent.deletion (
    cause_id uuid NOT NULL,
    request_id uuid PRIMARY KEY REFERENCES consent.request,
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    closed_at timestamptz,
    -- When every module has deleted what no law needs.
    unneeded_at timestamptz,
    -- When the last legal period ends, and what is kept until then.
    due_at timestamptz,
    kept jsonb,
    tried_at timestamptz,
    certificate_id uuid UNIQUE,
    deleted text[],
    key_destroyed_at timestamptz,
    hash bytea,
    certified_at timestamptz,
    CHECK (unneeded_at IS NULL OR (closed_at IS NOT NULL AND due_at IS NOT NULL
        AND kept IS NOT NULL)),
    CHECK (certificate_id IS NULL OR (unneeded_at IS NOT NULL AND deleted IS NOT NULL
        AND hash IS NOT NULL AND certified_at IS NOT NULL AND key_destroyed_at IS NOT NULL))
);
CREATE INDEX deletion_open ON consent.deletion (tried_at NULLS FIRST, request_id)
    WHERE closed_at IS NOT NULL AND certificate_id IS NULL;
CREATE INDEX deletion_party ON consent.deletion (party_id) WHERE closed_at IS NOT NULL;
SELECT kit.keep('consent.deletion', 'state');

-- What each module has done: `unneeded` first, then `party`, `media` and `rest` at the end.
CREATE TABLE consent.erase_step (
    cause_id uuid NOT NULL,
    request_id uuid NOT NULL REFERENCES consent.deletion,
    step text NOT NULL CHECK (step IN ('unneeded', 'party', 'media', 'rest')),
    module text NOT NULL CHECK (module ~ '^[a-z][a-z-]{0,39}$'),
    state text NOT NULL CHECK (state IN ('done', 'failed')),
    PRIMARY KEY (request_id, step, module)
);
SELECT kit.keep('consent.erase_step', 'state');

CREATE FUNCTION consent.guard_step() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d consent.deletion;
BEGIN
    PERFORM pg_advisory_xact_lock_shared(7390, 0);
    SELECT * INTO d FROM consent.deletion AS x WHERE x.request_id = NEW.request_id;
    IF TG_OP = 'UPDATE' AND (OLD.state = 'done' OR (NEW.request_id, NEW.step, NEW.module)
        IS DISTINCT FROM (OLD.request_id, OLD.step, OLD.module)) THEN
        RAISE EXCEPTION 'what is done stays done' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'done' AND (d.closed_at IS NULL OR NOT consent.rules_complete()
        OR consent.covered(ARRAY[d.party_id], NULL)
        OR (NEW.step <> 'unneeded' AND NOT coalesce(d.due_at <= clock_timestamp(), false))) THEN
        RAISE EXCEPTION 'nothing may be deleted here' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON consent.erase_step
    FOR EACH ROW EXECUTE FUNCTION consent.guard_step();

CREATE FUNCTION consent.guard_deletion() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.closed_at IS NOT NULL OR NEW.certificate_id IS NOT NULL THEN
            RAISE EXCEPTION 'a deletion has not run yet' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.request_id, NEW.party_id) IS DISTINCT FROM (OLD.request_id, OLD.party_id)
        OR OLD.certificate_id IS NOT NULL
        OR (OLD.closed_at IS NOT NULL AND NEW.closed_at IS DISTINCT FROM OLD.closed_at)
        OR (OLD.unneeded_at IS NOT NULL AND (NEW.unneeded_at, NEW.due_at, NEW.kept)
            IS DISTINCT FROM (OLD.unneeded_at, OLD.due_at, OLD.kept)) THEN
        RAISE EXCEPTION 'a deletion keeps what it says' USING ERRCODE = 'WC003';
    END IF;
    -- CNS-052: a consent that is being given ends before the closing or is refused after it.
    IF OLD.closed_at IS NULL AND NEW.closed_at IS NOT NULL THEN
        PERFORM pg_advisory_xact_lock(7381, hashtext(NEW.party_id));
    END IF;
    -- CNS-054: no period that a law asks for is cut short.
    IF OLD.unneeded_at IS NULL AND NEW.unneeded_at IS NOT NULL AND EXISTS (
        SELECT FROM consent.retention_rule AS r WHERE r.minimum_days > 0
            AND NEW.due_at < NEW.closed_at + r.minimum_days * interval '1 day') THEN
        RAISE EXCEPTION 'a legal period is longer' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.certificate_id IS NOT NULL THEN
        PERFORM pg_advisory_xact_lock_shared(7390, 0);
        IF NEW.due_at > clock_timestamp() OR consent.covered(ARRAY[NEW.party_id], NULL)
            OR EXISTS (SELECT FROM consent.erase_step AS s
                WHERE s.request_id = NEW.request_id AND s.state = 'failed')
            OR (SELECT count(DISTINCT s.step) FROM consent.erase_step AS s
                WHERE s.request_id = NEW.request_id AND s.step IN ('party', 'media')) < 2 THEN
            RAISE EXCEPTION 'the deletion is not complete' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON consent.deletion
    FOR EACH ROW EXECUTE FUNCTION consent.guard_deletion();

-- A deletion cannot be given up once the account is closed.
-- CNS-052: once the account is closed nothing is given for it any more, whoever writes.
CREATE FUNCTION consent.account_closed(p_party text) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock_shared(7381, hashtext(p_party));
    RETURN EXISTS (SELECT FROM consent.deletion AS d
        WHERE d.party_id = p_party AND d.closed_at IS NOT NULL);
END;
$$;
GRANT EXECUTE ON FUNCTION consent.account_closed(text) TO consent_write;

CREATE FUNCTION consent.guard_closed() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF consent.account_closed(NEW.party_id) THEN
        RAISE EXCEPTION 'the account is closed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_closed BEFORE INSERT ON consent.record
    FOR EACH ROW EXECUTE FUNCTION consent.guard_closed();

CREATE FUNCTION consent.guard_given_up() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'refused' AND EXISTS (SELECT FROM consent.deletion AS d
        WHERE d.request_id = NEW.id AND d.closed_at IS NOT NULL) THEN
        RAISE EXCEPTION 'the account is closed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_given_up BEFORE UPDATE ON consent.request
    FOR EACH ROW EXECUTE FUNCTION consent.guard_given_up();

CREATE OR REPLACE FUNCTION consent.request_json(r consent.request) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', r.id, 'partyId', r.party_id,
        'requestedBy', r.requested_by, 'type', 'CONSENT_REQUEST_TYPE_' || upper(r.type),
        'purposes', (SELECT coalesce(jsonb_agg('CONSENT_PURPOSE_' || upper(p)), '[]')
            FROM unnest(r.purposes) AS p),
        'state', 'CONSENT_REQUEST_STATE_' || upper(r.state),
        'stateSince', consent.instant(r.state_since),
        'receivedAt', consent.instant(r.received_at),
        'deadlineAt', consent.instant(r.deadline_at), 'refusalCode', r.refusal_code,
        'fileRef', CASE WHEN r.file_expires_at > clock_timestamp() THEN r.file_ref END,
        'fileExpiresAt', consent.instant(r.file_expires_at),
        'certificateId', (SELECT d.certificate_id FROM consent.deletion AS d
            WHERE d.request_id = r.id),
        'etag', r.version::text))::text;
$$;

-- CNS-052: every consent of the party ends; acceptances stay as the proof of the contract.
CREATE FUNCTION consent.end_party(p_party text) RETURNS SETOF text
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE consent.record AS r SET state = 'withdrawn', end_reason = 'account_closed',
        ended_at = date_trunc('milliseconds', clock_timestamp())
    WHERE r.id IN (SELECT d.id FROM consent.record AS d WHERE d.party_id = p_party
        AND d.kind = 'consent' AND d.state = 'given' ORDER BY d.id FOR UPDATE)
    RETURNING consent.record_json(r.*);
$$;

-- Takes the deletions that wait for work, so that two programs do not do the same at once.
CREATE FUNCTION consent.take_deletions(p_lease_ms bigint, p_limit integer)
RETURNS TABLE (request_id text, party_id text, stage text)
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE consent.deletion AS d SET tried_at = clock_timestamp()
    WHERE d.request_id IN (SELECT x.request_id FROM consent.deletion AS x
        WHERE x.closed_at IS NOT NULL AND x.certificate_id IS NULL
            AND (x.unneeded_at IS NULL OR x.due_at <= clock_timestamp())
            AND (x.tried_at IS NULL
                OR x.tried_at <= clock_timestamp() - p_lease_ms * interval '1 millisecond')
        ORDER BY x.tried_at NULLS FIRST, x.request_id LIMIT p_limit FOR UPDATE SKIP LOCKED)
    RETURNING d.request_id::text, d.party_id,
        CASE WHEN d.unneeded_at IS NULL THEN 'unneeded' ELSE 'end' END;
$$;

-- Every module has deleted what no law needs: what is kept and until when is now fixed.
CREATE FUNCTION consent.note_unneeded(p_request uuid) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE consent.deletion AS d SET unneeded_at = clock_timestamp(),
        due_at = coalesce((SELECT max(d.closed_at + r.period_days * interval '1 day')
            FROM consent.retention_rule AS r WHERE r.minimum_days > 0), d.closed_at),
        kept = (SELECT coalesce(jsonb_agg(jsonb_build_object('category', r.category,
                'law', r.law, 'until', to_char((d.closed_at + r.period_days * interval '1 day')
                    AT TIME ZONE 'UTC', 'YYYY-MM-DD')) ORDER BY r.category), '[]')
            FROM consent.retention_rule AS r WHERE r.minimum_days > 0),
        tried_at = NULL
    WHERE d.request_id = p_request AND d.unneeded_at IS NULL;
$$;

-- CNS-053 and CNS-054: the certificate, only if the database agrees that all is done.
CREATE FUNCTION consent.certify(p_request uuid, p_certificate uuid) RETURNS SETOF text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d consent.deletion;
    gone text[];
    now_at timestamptz := date_trunc('milliseconds', clock_timestamp());
BEGIN
    SELECT * INTO d FROM consent.deletion AS x WHERE x.request_id = p_request FOR UPDATE;
    IF d.certificate_id IS NOT NULL THEN
        RETURN;
    END IF;
    gone := ARRAY(SELECT c FROM unnest(consent.categories()) AS c WHERE NOT EXISTS
        (SELECT FROM jsonb_array_elements(d.kept) AS k WHERE k ->> 'category' = c) ORDER BY c);
    UPDATE consent.deletion AS x SET certificate_id = p_certificate, deleted = gone,
        key_destroyed_at = now_at, certified_at = now_at,
        hash = sha256(convert_to(jsonb_build_object('id', p_certificate, 'party', d.party_id,
            'request', p_request, 'deleted', to_jsonb(gone), 'kept', d.kept,
            'at', consent.instant(now_at))::text, 'UTF8'))
    WHERE x.request_id = p_request;
    RETURN NEXT d.party_id;
END;
$$;

-- What a deletion keeps, shown before it is confirmed (CNS-050). A category under a hold is
-- only said to be kept by law (CNS-063).
CREATE FUNCTION consent.preview(p_party text) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE WHEN consent.rules_complete() THEN jsonb_build_object(
        'deletedAtOnce', coalesce(jsonb_agg(r.category ORDER BY r.category)
            FILTER (WHERE r.minimum_days = 0 AND NOT h.held), '[]'),
        'kept', coalesce(jsonb_agg(jsonb_build_object('category', r.category,
                'law', CASE WHEN r.minimum_days > 0 THEN r.law ELSE 'required_by_law' END)
            ORDER BY r.category) FILTER (WHERE r.minimum_days > 0 OR h.held), '[]'))::text END
    FROM consent.retention_rule AS r,
        LATERAL (SELECT consent.covered(ARRAY[p_party], r.category) AS held) AS h;
$$;

GRANT EXECUTE ON FUNCTION consent.preview(text) TO consent_write, consent_read;
GRANT EXECUTE ON FUNCTION consent.end_party(text), consent.take_deletions(bigint, integer),
    consent.note_unneeded(uuid), consent.certify(uuid, uuid) TO consent_write;
