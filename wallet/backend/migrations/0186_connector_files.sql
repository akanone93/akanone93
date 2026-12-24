-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Incoming files (connectors.md §2.6, §3.6). The database holds the changes of state, one
-- file of a number, one in processing for each kind, the order of the numbers and the chain
-- of balances; content stays sealed and is gone when a file is final (CNX-051 to CNX-054).

CREATE TABLE connector.file (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    connector_id text NOT NULL REFERENCES connector.registration,
    kind text NOT NULL CHECK (kind ~ '^[A-Za-z0-9_]{1,40}$'),
    direction text NOT NULL DEFAULT 'in' CHECK (direction IN ('in', 'out')),
    -- Two people have accepted a changed file, which may then repeat a number (CNX-052).
    accepted boolean NOT NULL DEFAULT false,
    -- Keyed hashes of the lines of a processed file; the content is gone by then.
    line_hashes text[],
    owner text NOT NULL,
    name text NOT NULL CHECK (name ~ '^([A-Za-z0-9_-][A-Za-z0-9._-]{0,254})?$'),
    size bigint NOT NULL DEFAULT 0 CHECK (size >= 0),
    sha256 text CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    file_number bigint NOT NULL DEFAULT 0 CHECK (file_number >= 0),
    previous_number bigint NOT NULL DEFAULT 0 CHECK (previous_number >= 0),
    line_count bigint NOT NULL DEFAULT 0 CHECK (line_count >= 0),
    header jsonb NOT NULL DEFAULT '{}',
    state text NOT NULL CHECK (state IN ('expected', 'missing', 'received', 'waiting',
        'changed', 'processing', 'processed', 'refused', 'dismissed', 'prepared', 'sent')),
    CHECK ((direction = 'out') = (state IN ('prepared', 'sent'))),
    next_line bigint NOT NULL DEFAULT 1 CHECK (next_line >= 1),
    faults jsonb NOT NULL DEFAULT '[]' CHECK (jsonb_array_length(faults) <= 100),
    sealed text[],
    day date,
    expected_at timestamptz,
    received_at timestamptz,
    processed_at timestamptz,
    added_by text,
    CHECK (state NOT IN ('processed', 'refused', 'dismissed') OR sealed IS NULL),
    CHECK (state <> 'processed' OR next_line = line_count + 1)
);
CREATE UNIQUE INDEX file_number_once ON connector.file (connector_id, kind, file_number)
    WHERE state IN ('waiting', 'processing', 'processed') AND file_number > 0 AND NOT accepted;
CREATE UNIQUE INDEX file_sent_once ON connector.file (connector_id, name) WHERE direction = 'out';
CREATE UNIQUE INDEX file_one_processing ON connector.file (connector_id, kind)
    WHERE state = 'processing';
CREATE UNIQUE INDEX file_day ON connector.file (connector_id, kind, day) WHERE day IS NOT NULL;
CREATE INDEX file_content ON connector.file (connector_id, kind, sha256);
CREATE INDEX file_state ON connector.file (state, connector_id, kind, file_number);
CREATE INDEX file_listed ON connector.file (connector_id, id);

-- Numbers that two people have decided will never come (CNX-053).
CREATE TABLE connector.skipped (
    cause_id uuid NOT NULL,
    connector_id text NOT NULL REFERENCES connector.registration,
    kind text NOT NULL,
    file_number bigint NOT NULL,
    PRIMARY KEY (connector_id, kind, file_number)
);
SELECT kit.keep('connector.skipped', 'history');

CREATE FUNCTION connector.last_number(p_connector text, p_kind text) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT max(n) FROM (
        SELECT file_number AS n FROM connector.file WHERE connector_id = p_connector
            AND kind = p_kind AND state = 'processed'
        UNION ALL
        SELECT file_number FROM connector.skipped WHERE connector_id = p_connector
            AND kind = p_kind) AS done;
$$;
GRANT EXECUTE ON FUNCTION connector.last_number(text, text) TO connector_write, connector_read;

-- Whether a file is the next of its sequence and continues its balances.
CREATE FUNCTION connector.follows(f connector.file) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(f.file_number = connector.last_number(f.connector_id, f.kind) + 1, true)
        AND NOT EXISTS (SELECT 1 FROM connector.file AS p
            WHERE p.connector_id = f.connector_id AND p.kind = f.kind AND p.state = 'processed'
                AND p.file_number = f.file_number - 1 AND p.header ? 'closing'
                AND p.header -> 'closing' IS DISTINCT FROM f.header -> 'opening')
        AND NOT EXISTS (SELECT 1 FROM connector.file AS e WHERE e.connector_id = f.connector_id
            AND e.kind = f.kind AND e.state IN ('waiting', 'processing')
            AND e.file_number < f.file_number);
$$;
GRANT EXECUTE ON FUNCTION connector.follows(connector.file) TO connector_write, connector_read;

CREATE FUNCTION connector.guard_file() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state NOT IN ('expected', 'received', 'prepared') OR NEW.next_line <> 1 THEN
            RAISE EXCEPTION 'a file begins expected or received' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.state IN ('processed', 'refused', 'dismissed') OR NEW.next_line < OLD.next_line
        OR (OLD.sha256 IS NOT NULL AND NEW.sha256 IS DISTINCT FROM OLD.sha256)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('expected', 'received'),
            ('expected', 'missing'), ('missing', 'received'), ('missing', 'dismissed'),
            ('received', 'waiting'), ('received', 'processing'), ('received', 'refused'),
            ('received', 'changed'), ('waiting', 'processing'), ('changed', 'processing'),
            ('changed', 'dismissed'), ('processing', 'processed'), ('prepared', 'sent'))) THEN
        RAISE EXCEPTION 'this change of a file is not drawn' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'changed' AND NEW.state = 'processing' THEN
        NEW.accepted := true;
    END IF;
    -- A changed file replaces nothing without two people; every other keeps its turn.
    IF NEW.state = 'processing' AND OLD.state IN ('received', 'waiting')
        AND NOT connector.follows(NEW) THEN
        RAISE EXCEPTION 'an earlier file is missing' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON connector.file
    FOR EACH ROW EXECUTE FUNCTION connector.guard_file();
SELECT kit.keep('connector.file', 'state');

-- Places a received file that has been read (§3.6) and says where it stands.
CREATE FUNCTION connector.place_file(p_id uuid, p_read text) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE f connector.file; n record; v_state text; v_last bigint;
BEGIN
    SELECT * INTO f FROM connector.file WHERE id = p_id;
    PERFORM pg_advisory_xact_lock(7364, hashtext(f.connector_id || ' ' || f.kind));
    SELECT * INTO f FROM connector.file WHERE id = p_id FOR UPDATE;
    IF f.state IS DISTINCT FROM 'received' THEN
        RETURN 'gone';
    END IF;
    SELECT * INTO n FROM jsonb_to_record(p_read::jsonb) AS n (size bigint, sha256 text,
        file_number bigint, previous_number bigint, line_count bigint, header jsonb,
        faults jsonb);
    v_last := connector.last_number(f.connector_id, f.kind);
    f.file_number := n.file_number;
    f.previous_number := n.previous_number;
    f.header := n.header;
    IF jsonb_array_length(n.faults) > 0 THEN
        v_state := 'refused';
    ELSIF n.file_number <= v_last OR EXISTS (SELECT 1 FROM connector.file AS o
            WHERE o.connector_id = f.connector_id AND o.kind = f.kind AND o.id <> f.id
                AND o.state IN ('waiting', 'processing', 'processed', 'changed')
                AND (o.file_number = n.file_number OR o.name = f.name)) THEN
        v_state := 'changed';
    ELSIF connector.follows(f) AND NOT EXISTS (SELECT 1 FROM connector.file AS o
            WHERE o.connector_id = f.connector_id AND o.kind = f.kind
                AND o.state = 'processing') THEN
        v_state := 'processing';
    ELSE
        v_state := 'waiting';
    END IF;
    UPDATE connector.file SET state = v_state, size = n.size, sha256 = coalesce(sha256, n.sha256),
        file_number = n.file_number, previous_number = n.previous_number,
        line_count = n.line_count, header = n.header, faults = n.faults,
        sealed = CASE WHEN v_state <> 'refused' THEN sealed END
    WHERE id = p_id;
    RETURN CASE WHEN v_state = 'waiting' AND n.file_number > v_last + 1 THEN 'gap'
        ELSE v_state END;
END;
$$;
GRANT EXECUTE ON FUNCTION connector.place_file(uuid, text) TO connector_write;

-- The waiting file that is next of its sequence goes into processing.
CREATE FUNCTION connector.start_files() RETURNS integer
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE f connector.file; v_started integer := 0;
BEGIN
    FOR f IN SELECT * FROM connector.file AS w WHERE w.state = 'waiting'
        ORDER BY w.connector_id, w.kind, w.file_number LIMIT 100 LOOP
        PERFORM pg_advisory_xact_lock(7364, hashtext(f.connector_id || ' ' || f.kind));
        IF connector.follows(f) AND NOT EXISTS (SELECT 1 FROM connector.file AS o
                WHERE o.connector_id = f.connector_id AND o.kind = f.kind
                    AND o.state = 'processing') THEN
            UPDATE connector.file SET state = 'processing' WHERE id = f.id AND state = 'waiting';
            v_started := v_started + 1;
        END IF;
    END LOOP;
    RETURN v_started;
END;
$$;
GRANT EXECUTE ON FUNCTION connector.start_files() TO connector_write;

CREATE FUNCTION connector.file_json(p_id uuid) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', f.id, 'connectorId', f.connector_id,
        'kind', f.kind, 'direction', 'CONNECTOR_FILE_DIRECTION_' || upper(f.direction), 'name', f.name,
        'size', f.size::text, 'sha256', f.sha256, 'fileNumber', f.file_number::text,
        'previousNumber', f.previous_number::text, 'lineCount', f.line_count::text,
        'totalDebit', f.header -> 'debit', 'totalCredit', f.header -> 'credit',
        'calculated', f.header -> 'calculated',
        'state', 'CONNECTOR_FILE_STATE_' || upper(f.state),
        'nextLine', CASE WHEN f.next_line > 1 THEN f.next_line::text END,
        'faults', nullif(f.faults, '[]'), 'expectedAt', connector.instant(f.expected_at),
        'receivedAt', connector.instant(f.received_at),
        'processedAt', connector.instant(f.processed_at), 'addedBy', f.added_by))::text
    FROM connector.file AS f WHERE f.id = p_id;
$$;
GRANT EXECUTE ON FUNCTION connector.file_json(uuid) TO connector_write, connector_read;
