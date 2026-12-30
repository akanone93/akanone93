-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Actions of staff on a customer (OPS-030 to 036). The content is not kept here: the change
-- of staff holds it. Only a mark of it and of the state of the subject stand in the row.
CREATE TABLE operations.action (
    id uuid PRIMARY KEY,
    action text NOT NULL,
    subject_id text NOT NULL,
    party_id text NOT NULL,
    view_id uuid REFERENCES operations.view (id),
    item_id text REFERENCES operations.item (id),
    class smallint NOT NULL CHECK (class BETWEEN 0 AND 4),
    preparer text NOT NULL,
    key uuid NOT NULL,
    reason text NOT NULL,
    change_id text,
    subject_mark bytea NOT NULL,
    content_mark bytea NOT NULL,
    state text NOT NULL DEFAULT 'prepared'
        CHECK (state IN ('prepared', 'sent', 'done', 'refused', 'rejected', 'stale')),
    approver text,
    refusal text,
    cause_id uuid NOT NULL,
    UNIQUE (preparer, key),
    CHECK ((view_id IS NULL) <> (item_id IS NULL)),
    CHECK (class = 0 OR change_id IS NOT NULL),
    CHECK (approver IS NULL OR approver <> preparer),
    CHECK (class < 2 OR state NOT IN ('sent', 'done', 'refused') OR approver IS NOT NULL)
);
CREATE INDEX action_view ON operations.action (view_id) WHERE view_id IS NOT NULL;
CREATE INDEX action_item ON operations.action (item_id) WHERE item_id IS NOT NULL;
SELECT kit.keep('operations.action', 'state');

CREATE FUNCTION operations.guard_action() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'prepared' OR NEW.approver IS NOT NULL THEN
            RAISE EXCEPTION 'an action begins prepared' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.id, NEW.action, NEW.subject_id, NEW.party_id, NEW.view_id, NEW.item_id, NEW.class,
            NEW.preparer, NEW.key, NEW.reason, NEW.change_id, NEW.subject_mark, NEW.content_mark)
        IS DISTINCT FROM (OLD.id, OLD.action, OLD.subject_id, OLD.party_id, OLD.view_id,
            OLD.item_id, OLD.class, OLD.preparer, OLD.key, OLD.reason, OLD.change_id,
            OLD.subject_mark, OLD.content_mark)
        OR (OLD.approver IS NOT NULL AND NEW.approver IS DISTINCT FROM OLD.approver)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('prepared', 'sent'),
            ('prepared', 'rejected'), ('prepared', 'stale'), ('sent', 'done'),
            ('sent', 'refused'))) THEN
        RAISE EXCEPTION 'the action cannot change so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_action BEFORE INSERT OR UPDATE ON operations.action
    FOR EACH ROW EXECUTE FUNCTION operations.guard_action();
