-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What leaves for the general ledger and the warehouse, and the erasure of a person
-- (RPT-050 to RPT-058).

CREATE TABLE report.gl_delivery (
    business_date date PRIMARY KEY,
    state text NOT NULL CHECK (state IN ('blocked', 'queued', 'delivered')),
    source_sum bytea NOT NULL CHECK (length(source_sum) = 32),
    mapping_version integer CHECK (mapping_version > 0),
    control_sum bytea,
    file bytea,
    line_count integer CHECK (line_count >= 0),
    receipt_ref text CHECK (length(receipt_ref) BETWEEN 1 AND 200),
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    first_try timestamptz,
    alerted boolean NOT NULL DEFAULT false,
    revision bigint NOT NULL DEFAULT 1,
    cause_id uuid NOT NULL,
    -- A blocked day has nothing that could be sent.
    CHECK ((state = 'blocked') = (file IS NULL)),
    CHECK ((file IS NULL) = (control_sum IS NULL)
        AND (file IS NULL) = (mapping_version IS NULL)
        AND (file IS NULL) = (line_count IS NULL)),
    CHECK (control_sum = sha256(file)),
    CHECK (state <> 'delivered' OR receipt_ref IS NOT NULL)
);
CREATE INDEX gl_open ON report.gl_delivery (business_date) WHERE state <> 'delivered';

CREATE TABLE report.gl_line (
    business_date date NOT NULL REFERENCES report.gl_delivery (business_date),
    account text NOT NULL CHECK (account ~ '^[A-Za-z0-9._-]{1,64}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    debit bigint NOT NULL CHECK (debit >= 0),
    credit bigint NOT NULL CHECK (credit >= 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (business_date, account, currency)
);
SELECT kit.keep('report.gl_line', 'history');

CREATE FUNCTION report.guard_gl() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state = 'delivered' THEN
            RAISE EXCEPTION 'a day is not born delivered' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    -- The date and the file of a day are fixed once (RPT-052).
    IF TG_OP = 'DELETE' OR NEW.business_date <> OLD.business_date
        OR (OLD.file IS NOT NULL AND (NEW.file, NEW.control_sum, NEW.mapping_version,
                NEW.line_count, NEW.source_sum)
            IS DISTINCT FROM (OLD.file, OLD.control_sum, OLD.mapping_version, OLD.line_count,
                OLD.source_sum))
        OR (OLD.state, NEW.state) NOT IN (('blocked', 'blocked'), ('blocked', 'queued'),
            ('queued', 'queued'), ('queued', 'delivered'), ('delivered', 'queued')) THEN
        RAISE EXCEPTION 'a delivery does not change so' USING ERRCODE = 'WC003';
    END IF;
    NEW.revision := OLD.revision + 1;
    RETURN NEW;
END $$;
CREATE TRIGGER gl_guard BEFORE INSERT OR UPDATE OR DELETE ON report.gl_delivery
    FOR EACH ROW EXECUTE FUNCTION report.guard_gl();

-- At the commit, what is to be sent has all its lines and they balance in each currency.
CREATE FUNCTION report.guard_gl_balance() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    wanted integer;
BEGIN
    SELECT d.line_count INTO wanted FROM report.gl_delivery d
        WHERE d.business_date = NEW.business_date;
    IF wanted IS NULL THEN
        IF TG_TABLE_NAME = 'gl_line' THEN
            RAISE EXCEPTION 'a blocked day has no lines' USING ERRCODE = 'WC003';
        END IF;
        RETURN NULL;
    END IF;
    IF (SELECT count(*) FROM report.gl_line l WHERE l.business_date = NEW.business_date)
        <> wanted
        OR EXISTS (SELECT 1 FROM report.gl_line l WHERE l.business_date = NEW.business_date
            GROUP BY l.currency HAVING sum(l.debit) <> sum(l.credit)) THEN
        RAISE EXCEPTION 'the lines of a day are whole and balance' USING ERRCODE = 'WC003';
    END IF;
    RETURN NULL;
END $$;
CREATE CONSTRAINT TRIGGER gl_balance AFTER INSERT OR UPDATE ON report.gl_delivery
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION report.guard_gl_balance();
CREATE CONSTRAINT TRIGGER gl_line_balance AFTER INSERT ON report.gl_line
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION report.guard_gl_balance();
SELECT kit.keep('report.gl_delivery', 'state');

CREATE TABLE report.warehouse_batch (
    day date NOT NULL,
    data_set text NOT NULL CHECK (data_set ~ '^[a-z][a-z0-9_]{0,63}$'),
    schema_version integer NOT NULL CHECK (schema_version > 0),
    content bytea NOT NULL,
    sha256 bytea NOT NULL,
    row_count bigint NOT NULL CHECK (row_count >= 0),
    state text NOT NULL CHECK (state IN ('queued', 'delivered')),
    receipt_ref text CHECK (length(receipt_ref) BETWEEN 1 AND 200),
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    first_try timestamptz,
    alerted boolean NOT NULL DEFAULT false,
    revision bigint NOT NULL DEFAULT 1,
    cause_id uuid NOT NULL,
    PRIMARY KEY (day, data_set, schema_version),
    CHECK (sha256 = sha256(content)),
    -- No ID of a person leaves, whatever column it came from (RPT-055).
    CHECK (position(convert_to('pty_', 'UTF8') IN content) = 0),
    CHECK (state <> 'delivered' OR receipt_ref IS NOT NULL)
);
CREATE INDEX warehouse_queued ON report.warehouse_batch (day, data_set, schema_version)
    WHERE state = 'queued';
CREATE FUNCTION report.guard_batch() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' OR (NEW.day, NEW.data_set, NEW.schema_version, NEW.content,
            NEW.sha256, NEW.row_count)
        IS DISTINCT FROM (OLD.day, OLD.data_set, OLD.schema_version, OLD.content,
            OLD.sha256, OLD.row_count) THEN
        RAISE EXCEPTION 'a batch does not change' USING ERRCODE = 'WC003';
    END IF;
    NEW.revision := OLD.revision + 1;
    RETURN NEW;
END $$;
CREATE TRIGGER batch_guard BEFORE UPDATE OR DELETE ON report.warehouse_batch
    FOR EACH ROW EXECUTE FUNCTION report.guard_batch();
SELECT kit.keep('report.warehouse_batch', 'state');

-- Persons who were erased: a digest of the ID, so that nothing brings them back, and the
-- pseudonym for the deletion list of the warehouse (RPT-056).
CREATE TABLE report.erased (
    party_digest bytea PRIMARY KEY CHECK (length(party_digest) = 32),
    pseudonym text NOT NULL CHECK (pseudonym ~ '^psn_[0-9a-f]{32}$'),
    erased_at timestamptz NOT NULL,
    listed_on date,
    cause_id uuid NOT NULL
);
CREATE INDEX erased_unlisted ON report.erased (pseudonym) WHERE listed_on IS NULL;
SELECT kit.keep('report.erased', 'state');

CREATE INDEX fact_of_party ON report.fact (party_id) WHERE party_id IS NOT NULL;
CREATE INDEX fact_of_day ON report.fact (business_date, data_set, record_key);
CREATE INDEX line_of_party ON report.run_line (party_id) WHERE party_id IS NOT NULL;

-- A line leaves a run only by the erasure of its person, which runs as the owner.
CREATE FUNCTION report.guard_line_removal() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' OR current_user <> (SELECT pg_get_userbyid(c.relowner)
        FROM pg_class c WHERE c.oid = TG_RELID) THEN
        RAISE EXCEPTION 'a line does not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN OLD;
END $$;
CREATE TRIGGER line_kept BEFORE UPDATE OR DELETE ON report.run_line
    FOR EACH ROW EXECUTE FUNCTION report.guard_line_removal();

CREATE OR REPLACE FUNCTION report.guard_fact() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    owner boolean := current_user = (SELECT pg_get_userbyid(c.relowner)
        FROM pg_class c WHERE c.oid = TG_RELID);
BEGIN
    IF TG_OP = 'DELETE' OR NEW.data_set <> OLD.data_set
        OR (NEW.record_key <> OLD.record_key
            AND NOT (owner AND OLD.party_id IS NOT NULL AND NEW.party_id IS NULL))
        OR NEW.version < OLD.version
        OR (NEW.version = OLD.version AND NOT owner) THEN
        RAISE EXCEPTION 'a record only moves forward' USING ERRCODE = 'WC003';
    END IF;
    NEW.changed_at := clock_timestamp();
    RETURN NEW;
END $$;

-- A late event or a rebuild does not bring an erased person back.
CREATE FUNCTION report.forget_erased() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.party_id IS NOT NULL AND EXISTS (SELECT 1 FROM report.erased e
        WHERE e.party_digest = sha256(convert_to(NEW.party_id, 'UTF8'))) THEN
        -- The key of a declaration holds the ID itself.
        IF NEW.data_set = 'tax_residence' THEN
            RETURN NULL;
        END IF;
        NEW.party_id := NULL;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER fact_erased BEFORE INSERT OR UPDATE ON report.fact
    FOR EACH ROW EXECUTE FUNCTION report.forget_erased();

-- Removes a person from the read models and the lines of runs, and ends every run that
-- held them; a file of a return to an authority stays, as the law asks.
CREATE FUNCTION report.erase(p_party text, p_digest bytea, p_pseudonym text, p_at bigint)
RETURNS bigint LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO report.erased (party_digest, pseudonym, erased_at)
    VALUES (p_digest, p_pseudonym, timestamptz 'epoch' + p_at * interval '1 millisecond')
    ON CONFLICT (party_digest) DO NOTHING;
    UPDATE report.fact f SET party_id = NULL,
        record_key = CASE WHEN f.data_set = 'tax_residence'
            THEN 'erased_' || replace(gen_random_uuid()::text, '-', '') ELSE f.record_key END,
        detail = CASE WHEN f.data_set = 'tax_residence' THEN NULL ELSE f.detail END,
        live = f.live AND f.data_set <> 'tax_residence'
    WHERE f.party_id = p_party;
    WITH gone AS (
        DELETE FROM report.run_line l WHERE l.party_id = p_party RETURNING l.run_id
    )
    UPDATE report.run r SET state = CASE r.state WHEN 'ready' THEN 'expired'
        ELSE 'cancelled' END, lease_until = NULL
    WHERE r.id IN (SELECT g.run_id FROM gone g) AND r.state IN ('ready', 'running', 'queued')
        AND NOT EXISTS (SELECT 1 FROM report.submission s WHERE s.report_id = r.id);
    SELECT count(*) FROM report.erased e WHERE e.party_digest = p_digest;
$$;
GRANT EXECUTE ON FUNCTION report.erase(text, bytea, text, bigint) TO report_write;
