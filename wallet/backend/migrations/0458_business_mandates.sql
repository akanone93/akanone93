-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Mandates that a company uploads (BUS-084, W-0024 no. 43). What is uploaded is only a
-- proposal: it becomes a mandate after another person confirmed it, or the sole owner and the
-- waiting time, and after the yes of the payer where the network can ask for it.

CREATE TABLE business.mandate_upload (
    id uuid PRIMARY KEY,
    account_id text NOT NULL REFERENCES business.account (id),
    reference text NOT NULL CHECK (reference ~ '^[A-Za-z0-9-]{1,35}$'),
    external_ref text NOT NULL CHECK (external_ref ~ '^xac_[0-9a-hjkmnp-tv-z]{26}$'),
    masked text NOT NULL CHECK (length(masked) BETWEEN 1 AND 100),
    payer_hash text NOT NULL CHECK (payer_hash ~ '^[0-9a-f]{64}$'),
    -- The payer, where the wallet knows whose account it is.
    payer_party text CHECK (payer_party ~ '^pty_'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    max_minor bigint NOT NULL CHECK (max_minor > 0),
    signed_on date NOT NULL,
    -- The signed document stands in the vault under the ID of this row; here is only its hash.
    media_type text NOT NULL
        CHECK (media_type IN ('application/pdf', 'image/jpeg', 'image/png')),
    document_hash text NOT NULL CHECK (document_hash ~ '^[0-9a-f]{64}$'),
    proposed_by text NOT NULL CHECK (proposed_by ~ '^pty_'),
    confirmed_by text CHECK (confirmed_by ~ '^pty_'),
    holds_from timestamptz,
    state text NOT NULL CHECK (state IN ('proposed', 'waiting_period', 'asking', 'active',
        'refused', 'ended')),
    told boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    CONSTRAINT upload_confirmed CHECK (num_nulls(confirmed_by, holds_from) IN (0, 2)
        AND (state NOT IN ('waiting_period', 'asking', 'active', 'refused')
            OR confirmed_by IS NOT NULL))
);
CREATE UNIQUE INDEX mandate_upload_open ON business.mandate_upload (account_id, reference)
    WHERE state NOT IN ('refused', 'ended');
CREATE INDEX mandate_upload_account ON business.mandate_upload (account_id, id);
CREATE INDEX mandate_upload_payer ON business.mandate_upload (payer_party, id)
    WHERE payer_party IS NOT NULL;
CREATE INDEX mandate_upload_due ON business.mandate_upload (holds_from, id)
    WHERE state IN ('waiting_period', 'asking');
CREATE INDEX mandate_upload_untold ON business.mandate_upload (id)
    WHERE state = 'active' AND payer_party IS NOT NULL AND NOT told;
SELECT kit.keep('business.mandate_upload', 'state');

-- What was uploaded stays as it was; it only goes forward, and the own confirmation is that of
-- a sole owner, who waits.
CREATE FUNCTION business.guard_mandate_upload() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    moving constant text[] := '{state,confirmed_by,holds_from,told,cause_id}';
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'proposed' OR NEW.confirmed_by IS NOT NULL OR NEW.told
            OR NEW.signed_on > business.today() THEN
            RAISE EXCEPTION 'an upload begins proposed' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF to_jsonb(NEW) - moving IS DISTINCT FROM to_jsonb(OLD) - moving
        OR (OLD.confirmed_by IS NOT NULL AND (NEW.confirmed_by, NEW.holds_from)
            IS DISTINCT FROM (OLD.confirmed_by, OLD.holds_from))
        OR (OLD.told AND NOT NEW.told)
        OR (NEW.state <> OLD.state AND NOT coalesce(CASE OLD.state
            WHEN 'proposed' THEN NEW.state IN ('waiting_period', 'asking', 'ended')
            WHEN 'waiting_period' THEN NEW.state = 'ended' OR (NEW.state = 'asking'
                AND NEW.holds_from <= transaction_timestamp())
            WHEN 'asking' THEN NEW.state IN ('active', 'refused', 'ended')
            WHEN 'active' THEN NEW.state = 'ended'
            ELSE false END, false)) THEN
        RAISE EXCEPTION 'an uploaded mandate is fixed' USING ERRCODE = 'WC003';
    END IF;
    -- Never below the lowest bound of `business.ownerChangeDelay` (§9).
    IF OLD.confirmed_by IS NULL AND NEW.confirmed_by = NEW.proposed_by
        AND NOT coalesce(NEW.state = 'waiting_period'
            AND NEW.holds_from >= transaction_timestamp() + interval '24 hours'
            AND EXISTS (SELECT 1 FROM business.account a WHERE a.id = NEW.account_id
                AND a.mode = 'single_owner' AND NEW.confirmed_by = ANY (a.owner_ids)), false) THEN
        RAISE EXCEPTION 'a second person confirms' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER mandate_upload_guard BEFORE INSERT OR UPDATE ON business.mandate_upload
    FOR EACH ROW EXECUTE FUNCTION business.guard_mandate_upload();

-- As the interface shows it. A payer does not see who works for the company.
CREATE FUNCTION business.mandate_shown(u business.mandate_upload, p_company text)
RETURNS jsonb LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('mandateId', (u).id, 'companyId', p_company,
        'reference', (u).reference, 'externalRef', (u).external_ref, 'masked', (u).masked,
        'largest', jsonb_build_object('currencyCode', (u).currency,
            'minorUnits', (u).max_minor::text),
        'signedOn', (u).signed_on, 'documentSha256', (u).document_hash,
        'state', 'BUSINESS_MANDATE_STATE_' || upper((u).state),
        'proposedBy', (u).proposed_by, 'confirmedBy', (u).confirmed_by,
        'holdsFrom', business.utc((u).holds_from)));
$$;

-- Whether the person is a user of this company with this right on files (§10.2).
CREATE FUNCTION business.holds_on_files(p_account text, p_person text, p_actions text[])
RETURNS boolean LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM business.member m, jsonb_array_elements(m.rights) AS r
        WHERE m.account_id = p_account AND m.party_id = p_person AND m.state = 'active'
        AND NOT m.external AND r ->> 'service' = 'BUSINESS_RIGHT_SERVICE_FILES'
        AND r -> 'actions' ?| p_actions);
$$;

-- Why this company cannot upload a mandate of this reference and signing day; nothing if it can.
CREATE FUNCTION business.mandate_hindrance(p_account text, p_reference text, p_signed date,
    p_days integer) RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE WHEN NOT coalesce(p_days > 0 AND p_signed <= business.today()
            AND p_signed + p_days >= business.today(), false) THEN 'SIGNED'
        WHEN EXISTS (SELECT 1 FROM business.mandate m WHERE m.account_id = p_account
            AND m.reference = p_reference)
        OR EXISTS (SELECT 1 FROM business.mandate_upload u WHERE u.account_id = p_account
            AND u.reference = p_reference AND u.state NOT IN ('refused', 'ended'))
        THEN 'STATE' END;
$$;

CREATE FUNCTION business.upload_mandate(p_account text, p_person text, p jsonb,
    p_days integer) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
    v_signed date := (p ->> 'signed_on')::date;
    hindrance text;
BEGIN
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    IF company.state IS DISTINCT FROM 'active' OR NOT business.holds_on_files(p_account,
        p_person, ARRAY['BUSINESS_ACTION_CREATE']) THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    END IF;
    hindrance := business.mandate_hindrance(p_account, p ->> 'reference', v_signed, p_days);
    IF hindrance IS NOT NULL THEN
        RETURN jsonb_build_object('outcome', hindrance);
    END IF;
    INSERT INTO business.mandate_upload (id, account_id, reference, external_ref, masked,
        payer_hash, payer_party, currency, max_minor, signed_on, media_type,
        document_hash, proposed_by, state)
    VALUES ((p ->> 'id')::uuid, p_account, p ->> 'reference', p ->> 'external_ref',
        p ->> 'masked', p ->> 'payer_hash', p ->> 'payer', p ->> 'currency',
        (p ->> 'max_minor')::bigint, v_signed, p ->> 'media_type',
        p ->> 'document_hash', p_person, 'proposed');
    PERFORM business.note(p_account, p_person, 'mandate.uploaded', p ->> 'id', NULL);
    RETURN jsonb_build_object('outcome', 'OK', 'mandate',
        (SELECT business.mandate_shown(u, company.party_id) FROM business.mandate_upload u
        WHERE u.id = (p ->> 'id')::uuid));
END $$;

-- One upload of this company and the kind of its document.
CREATE FUNCTION business.get_mandate(p_account text, p_id uuid,
    OUT mandate text, OUT media text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT business.mandate_shown(u, a.party_id)::text, u.media_type
    FROM business.mandate_upload u JOIN business.account a ON a.id = u.account_id
    WHERE u.id = p_id AND u.account_id = p_account;
$$;

CREATE FUNCTION business.confirm_mandate(p_account text, p_id uuid, p_person text,
    p_document_hash text, p_wait bigint) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
    held business.mandate_upload;
    own boolean;
BEGIN
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    SELECT u.* INTO held FROM business.mandate_upload u
    WHERE u.id = p_id AND u.account_id = p_account FOR UPDATE;
    IF held.id IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    ELSIF company.state <> 'active' OR NOT business.holds_on_files(p_account, p_person,
        ARRAY['BUSINESS_ACTION_APPROVE']) THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    ELSIF held.state <> 'proposed' THEN
        RETURN jsonb_build_object('outcome', 'STATE');
    END IF;
    -- What the person has read is what the row names.
    IF p_document_hash IS DISTINCT FROM held.document_hash THEN
        RETURN jsonb_build_object('outcome', 'STATE');
    END IF;
    own := p_person = held.proposed_by;
    IF own AND NOT (company.mode = 'single_owner' AND p_person = ANY (company.owner_ids)) THEN
        RETURN jsonb_build_object('outcome', 'SAME_PERSON');
    END IF;
    UPDATE business.mandate_upload SET confirmed_by = p_person,
        state = CASE WHEN own THEN 'waiting_period' ELSE 'asking' END,
        holds_from = date_trunc('milliseconds', transaction_timestamp())
            + CASE WHEN own THEN make_interval(secs => p_wait) + interval '1 millisecond'
                ELSE interval '0' END
    WHERE id = p_id;
    PERFORM business.note(p_account, p_person, 'mandate.confirmed', p_id::text,
        held.document_hash);
    RETURN jsonb_build_object('outcome', 'OK', 'mandate',
        (SELECT business.mandate_shown(u, company.party_id) FROM business.mandate_upload u
        WHERE u.id = p_id));
END $$;

-- Ends an uploaded mandate for a user of the company, or for its payer where no account is
-- given. Nothing that was not yet sent is collected on it any more.
CREATE FUNCTION business.end_upload(p_account text, p_id uuid, p_person text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held business.mandate_upload;
    company business.account;
BEGIN
    SELECT u.* INTO held FROM business.mandate_upload u WHERE u.id = p_id
        AND CASE WHEN p_account IS NULL THEN u.payer_party = p_person
            ELSE u.account_id = p_account END;
    IF held.id IS NULL THEN
        RETURN 'NOT_FOUND';
    END IF;
    SELECT a.* INTO company FROM business.account a WHERE a.id = held.account_id FOR UPDATE;
    IF p_account IS NOT NULL AND NOT business.holds_on_files(p_account, p_person,
        ARRAY['BUSINESS_ACTION_CREATE', 'BUSINESS_ACTION_APPROVE']) THEN
        RETURN 'FORBIDDEN';
    END IF;
    SELECT u.* INTO held FROM business.mandate_upload u WHERE u.id = p_id FOR UPDATE;
    IF held.state = 'ended' THEN
        RETURN 'OK';
    ELSIF held.state = 'refused' THEN
        RETURN 'STATE';
    END IF;
    IF held.state = 'active' THEN
        UPDATE business.mandate SET ended_at = transaction_timestamp()
        WHERE account_id = held.account_id AND reference = held.reference
            AND source = 'uploaded' AND ended_at IS NULL;
    END IF;
    UPDATE business.mandate_upload SET state = 'ended' WHERE id = p_id;
    PERFORM business.note(held.account_id, p_person, 'mandate.ended', p_id::text, NULL);
    RETURN 'OK';
END $$;

-- The uploads of one company, or those whose payer is this person and which were confirmed.
CREATE FUNCTION business.list_mandates(p_account text, p_payer text, p_after uuid)
RETURNS jsonb LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH page AS (
        (SELECT u.id FROM business.mandate_upload u WHERE p_account IS NOT NULL
            AND u.account_id = p_account AND (p_after IS NULL OR u.id > p_after)
            ORDER BY u.id LIMIT 50)
        UNION ALL
        (SELECT u.id FROM business.mandate_upload u WHERE p_account IS NULL
            AND u.payer_party = p_payer AND u.confirmed_by IS NOT NULL
            AND (p_after IS NULL OR u.id > p_after) ORDER BY u.id LIMIT 50)
    )
    SELECT jsonb_strip_nulls(jsonb_build_object('mandates',
        (SELECT coalesce(jsonb_agg(CASE WHEN p_account IS NULL
            THEN business.mandate_shown(u, a.party_id) - '{proposedBy,confirmedBy}'::text[]
            ELSE business.mandate_shown(u, a.party_id) END ORDER BY u.id), '[]')
            FROM page p JOIN business.mandate_upload u ON u.id = p.id
            JOIN business.account a ON a.id = u.account_id),
        'nextPageToken', CASE WHEN (SELECT count(*) FROM page) = 50
            THEN (SELECT p.id FROM page p ORDER BY p.id DESC LIMIT 1) END,
        'asOf', business.utc(transaction_timestamp())));
$$;

-- What the worker does next: it asks for a yes, or tells the payer of a mandate that holds.
CREATE FUNCTION business.mandates_due(p_limit integer) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE business.mandate_upload SET state = 'asking' WHERE id IN (
        SELECT u.id FROM business.mandate_upload u WHERE u.state = 'waiting_period'
            AND u.holds_from <= transaction_timestamp()
        ORDER BY u.holds_from, u.id LIMIT p_limit FOR UPDATE SKIP LOCKED);
    RETURN (SELECT coalesce(jsonb_agg(jsonb_build_object('id', u.id,
            'company', a.party_id, 'payer', u.payer_party, 'account', u.external_ref,
            'reference', u.reference, 'currency', u.currency, 'largest', u.max_minor,
            'signed_on', u.signed_on, 'state', u.state)), '[]')
        FROM ((SELECT x.* FROM business.mandate_upload x WHERE x.state = 'asking'
                ORDER BY x.holds_from, x.id LIMIT p_limit)
            UNION ALL
            (SELECT x.* FROM business.mandate_upload x WHERE x.state = 'active'
                AND x.payer_party IS NOT NULL AND NOT x.told ORDER BY x.id LIMIT p_limit)) AS u
        JOIN business.account a ON a.id = u.account_id AND a.state = 'active');
END $$;

-- The payer or its bank said yes or no, or the network cannot ask, which `p_yes` says too: the
-- confirmation of the company then decides. Only now the mandate holds.
CREATE FUNCTION business.settle_mandate(p_id uuid, p_yes boolean, p_days integer)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held business.mandate_upload;
    company business.account;
    put text := 'NO';
BEGIN
    SELECT u.* INTO held FROM business.mandate_upload u WHERE u.id = p_id;
    SELECT a.* INTO company FROM business.account a WHERE a.id = held.account_id FOR UPDATE;
    SELECT u.* INTO held FROM business.mandate_upload u WHERE u.id = p_id FOR UPDATE;
    IF held.state IS DISTINCT FROM 'asking' OR company.state <> 'active' THEN
        RETURN 'LATER';
    END IF;
    IF p_yes THEN
        put := business.put_mandate(company.party_id, jsonb_build_object(
            'reference', held.reference, 'payer_hash', held.payer_hash,
            'currency', held.currency, 'signed_on', held.signed_on,
            'max_minor', held.max_minor::text, 'source', 'uploaded'), p_days);
    END IF;
    UPDATE business.mandate_upload SET state = CASE WHEN put = 'OK' THEN 'active'
        ELSE 'refused' END WHERE id = p_id;
    PERFORM business.note(held.account_id, 'system', CASE WHEN put = 'OK'
        THEN 'mandate.active' ELSE 'mandate.refused' END, p_id::text, NULL);
    RETURN CASE WHEN put = 'OK' THEN 'ACTIVE' ELSE 'REFUSED' END;
END $$;

CREATE FUNCTION business.mandate_told(p_id uuid) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE business.mandate_upload SET told = true WHERE id = p_id AND state = 'active';
    RETURN FOUND;
END $$;

REVOKE INSERT, UPDATE, DELETE ON business.mandate_upload FROM business_write;
GRANT EXECUTE ON FUNCTION
    business.mandate_hindrance(text, text, date, integer),
    business.upload_mandate(text, text, jsonb, integer),
    business.get_mandate(text, uuid),
    business.confirm_mandate(text, uuid, text, text, bigint),
    business.end_upload(text, uuid, text),
    business.list_mandates(text, text, uuid),
    business.mandates_due(integer),
    business.settle_mandate(uuid, boolean, integer),
    business.mandate_told(uuid)
    TO business_write;
