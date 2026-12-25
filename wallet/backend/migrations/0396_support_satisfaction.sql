-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- One question of satisfaction for a closed conversation, complaint or dispute, asked once and
-- answered once; the answer stands apart and changes no case (SUP-083).
CREATE TABLE support.satisfaction (
    subject_id uuid PRIMARY KEY,
    owner text NOT NULL CHECK (owner <> ''),
    asked_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    score integer CHECK (score BETWEEN 1 AND 5),
    answered_at timestamptz,
    cause_id uuid NOT NULL,
    CHECK ((score IS NULL) = (answered_at IS NULL)));
SELECT kit.keep('support.satisfaction', 'state');

CREATE FUNCTION support.guard_satisfaction() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.score IS NOT NULL OR NOT EXISTS (
            SELECT 1 FROM support.conversation AS c WHERE c.id = NEW.subject_id
                AND c.owner = NEW.owner AND c.state IN ('solved', 'closed')
            UNION ALL
            SELECT 1 FROM support.complaint AS p WHERE p.id = NEW.subject_id
                AND p.owner = NEW.owner AND p.state IN ('answered', 'closed')
            UNION ALL
            SELECT 1 FROM support.dispute AS d WHERE d.id = NEW.subject_id
                AND d.owner = NEW.owner AND d.state = 'closed') THEN
            RAISE EXCEPTION 'only the own closed case is asked about' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.score IS NOT NULL OR (NEW.subject_id, NEW.owner, NEW.asked_at)
        IS DISTINCT FROM (OLD.subject_id, OLD.owner, OLD.asked_at) THEN
        RAISE EXCEPTION 'a question is answered once' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON support.satisfaction
    FOR EACH ROW EXECUTE FUNCTION support.guard_satisfaction();
