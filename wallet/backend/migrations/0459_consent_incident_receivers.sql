-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Who leads an incident and whom it must be told, each with its deadline (security.md §8.3,
-- SCR-133). The notices that the country pack asks for besides these stay in incident_step.

ALTER TABLE consent.incident ADD COLUMN leader text CHECK (leader ~ '^stf_[0-9a-z]{26}$');

CREATE TABLE consent.incident_receiver (
    cause_id uuid NOT NULL,
    incident_id uuid NOT NULL REFERENCES consent.incident,
    receiver text NOT NULL CHECK (receiver IN ('data_protection_authority', 'persons_concerned',
        'supervisor', 'networks', 'fraud_office', 'platform_and_institutions')),
    due_at timestamptz NOT NULL,
    told_at timestamptz,
    receipt bytea,
    PRIMARY KEY (incident_id, receiver),
    CHECK ((told_at IS NULL) = (receipt IS NULL))
);
SELECT kit.keep('consent.incident_receiver', 'state');

CREATE FUNCTION consent.guard_receiver() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.told_at IS NOT NULL OR (NEW.incident_id, NEW.receiver, NEW.due_at)
        IS DISTINCT FROM (OLD.incident_id, OLD.receiver, OLD.due_at) THEN
        RAISE EXCEPTION 'a receiver keeps its deadline and its notice' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON consent.incident_receiver
    FOR EACH ROW EXECUTE FUNCTION consent.guard_receiver();

-- Opens what is not open yet. A receiver without known hours is due when the incident was found.
CREATE FUNCTION consent.open_receivers(p_incident uuid, p_names text[], p_hours integer[])
RETURNS TABLE (receiver text, due_at timestamptz)
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO consent.incident_receiver AS r (incident_id, receiver, due_at)
    SELECT i.id, n.name, i.found_at + n.hours * interval '1 hour'
    FROM consent.incident AS i, unnest(p_names, p_hours) AS n (name, hours)
    WHERE i.id = p_incident
    ON CONFLICT DO NOTHING
    RETURNING r.receiver, r.due_at;
$$;

CREATE FUNCTION consent.receivers_json(p_incident uuid) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object('receiver', r.receiver,
        'dueAt', consent.instant(r.due_at), 'toldAt', consent.instant(r.told_at)))
        ORDER BY r.due_at, r.receiver), '[]')
    FROM consent.incident_receiver AS r WHERE r.incident_id = p_incident;
$$;

CREATE OR REPLACE FUNCTION consent.incident_json(i consent.incident) RETURNS text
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
            FROM consent.incident_step AS s WHERE s.incident_id = i.id),
        'leaderId', i.leader, 'receivers', consent.receivers_json(i.id)))::text;
$$;

GRANT EXECUTE ON FUNCTION consent.receivers_json(uuid) TO consent_write, consent_read;
GRANT EXECUTE ON FUNCTION consent.open_receivers(uuid, text[], integer[]) TO consent_write;
