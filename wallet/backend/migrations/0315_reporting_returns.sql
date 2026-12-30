-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What a return needs to be prepared, sent once and watched (RPT-030 to RPT-036).

ALTER TABLE report.submission
    ADD COLUMN definition_code text,
    ADD COLUMN remind_at timestamptz,
    ADD COLUMN reminded boolean NOT NULL DEFAULT false,
    ADD COLUMN attempt integer NOT NULL DEFAULT 0,
    ADD COLUMN channel text CHECK (channel IN ('connector', 'download')),
    ADD COLUMN send_ref text,
    ADD COLUMN sending_since timestamptz,
    ADD COLUMN alerted boolean NOT NULL DEFAULT false,
    ADD COLUMN late boolean NOT NULL DEFAULT false,
    ADD COLUMN late_reason bytea,
    ADD COLUMN revision bigint NOT NULL DEFAULT 1,
    ADD CONSTRAINT submission_sending CHECK (sending_since IS NULL OR approver IS NOT NULL),
    -- A return that is sent late says why.
    ADD CONSTRAINT submission_late
        CHECK (state <> 'submitted' OR NOT late OR late_reason IS NOT NULL);
CREATE INDEX submission_page ON report.submission (due_at, id);
CREATE INDEX submission_unsent ON report.submission (due_at)
    WHERE send_ref IS NOT NULL AND state <> 'submitted';

CREATE OR REPLACE FUNCTION report.guard_submission() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' OR NEW.report_id IS NOT NULL THEN
            RAISE EXCEPTION 'an obligation begins open' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    -- A sent return is kept as it is (RPT-036).
    IF TG_OP = 'DELETE' OR OLD.state = 'submitted'
        OR (NEW.id, NEW.obligation_code, NEW.due_at, NEW.definition_code)
            IS DISTINCT FROM (OLD.id, OLD.obligation_code, OLD.due_at, OLD.definition_code)
        OR (OLD.late AND NOT NEW.late) THEN
        RAISE EXCEPTION 'a submission does not change so' USING ERRCODE = 'WC003';
    END IF;
    -- A changed file removes the approval, also from an approved return (RPT-032).
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('open', 'prepared'),
        ('prepared', 'approved'), ('prepared', 'open'), ('approved', 'prepared'),
        ('approved', 'sending'), ('sending', 'submitted'), ('sending', 'approved'),
        ('open', 'overdue'), ('prepared', 'overdue'), ('approved', 'overdue'),
        ('sending', 'overdue'), ('overdue', 'submitted')) THEN
        RAISE EXCEPTION 'a submission does not change so' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.approver IS NOT NULL AND NEW.approver IS NOT NULL
        AND (NEW.report_id, NEW.sha256, NEW.preparer, NEW.approver)
            IS DISTINCT FROM (OLD.report_id, OLD.sha256, OLD.preparer, OLD.approver) THEN
        RAISE EXCEPTION 'an approved file does not change' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.approver IS NULL AND NEW.approver IS NOT NULL
        AND (NEW.report_id, NEW.sha256, NEW.preparer)
            IS DISTINCT FROM (OLD.report_id, OLD.sha256, OLD.preparer) THEN
        RAISE EXCEPTION 'approval is a step of its own' USING ERRCODE = 'WC003';
    END IF;
    -- While a file is on its way, it is not exchanged.
    IF OLD.sending_since IS NOT NULL
        AND (NEW.report_id, NEW.sha256, NEW.approver, NEW.send_ref)
            IS DISTINCT FROM (OLD.report_id, OLD.sha256, OLD.approver, OLD.send_ref) THEN
        RAISE EXCEPTION 'a file that is being sent does not change' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.report_id IS DISTINCT FROM OLD.report_id AND NEW.report_id IS NOT NULL
        AND NOT EXISTS (SELECT 1 FROM report.run r
            WHERE r.id = NEW.report_id AND r.sha256 = NEW.sha256 AND r.state = 'ready') THEN
        RAISE EXCEPTION 'no finished file with this hash' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.report_id IS NOT NULL AND NEW.sha256 IS DISTINCT FROM OLD.sha256
        AND NOT EXISTS (SELECT 1 FROM report.run r
            WHERE r.id = NEW.report_id AND r.sha256 = NEW.sha256) THEN
        RAISE EXCEPTION 'no finished file with this hash' USING ERRCODE = 'WC003';
    END IF;
    -- Late is what was not on its way when its time passed.
    NEW.late := NEW.late OR (NEW.state = 'overdue' AND OLD.sending_since IS NULL);
    NEW.revision := OLD.revision + 1;
    RETURN NEW;
END $$;
