-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Changes with signatures (STF-030 to STF-038): who may prepare and sign each listed action, what
-- counts as a signature now, and the steps of a change. An action that is not listed is refused.

CREATE TABLE staff.action (
    cause_id uuid NOT NULL,
    op text PRIMARY KEY,
    min_class smallint NOT NULL,
    max_class smallint NOT NULL,
    preparers text[] NOT NULL,
    signers text[] NOT NULL,
    approvers smallint NOT NULL CHECK (approvers BETWEEN 1 AND 2),
    CHECK (min_class BETWEEN 1 AND 4 AND max_class BETWEEN min_class AND 4)
);
SELECT kit.keep('staff.action', 'history');

CREATE TABLE staff.change (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    module text NOT NULL,
    kind text NOT NULL,
    op text NOT NULL REFERENCES staff.action,
    ref text NOT NULL,
    digest bytea NOT NULL CHECK (octet_length(digest) = 32),
    content bytea NOT NULL,
    -- The bytes that a signature covers (proofs.md §4).
    signed_content bytea NOT NULL,
    effect text NOT NULL CHECK (effect IN ('tightens', 'neutral', 'loosens')),
    class smallint NOT NULL,
    amount_units bigint CHECK (amount_units >= 0),
    currency text,
    to_ref text,
    prepared_by uuid NOT NULL REFERENCES staff.person,
    prepared_at timestamptz NOT NULL,
    reason_sealed bytea NOT NULL,
    -- Whom an assignment or an emergency access concerns.
    subject_id uuid REFERENCES staff.person,
    -- The parties that the reference and the receiver name, whose own records these are.
    party_ids uuid[] NOT NULL,
    expires_at timestamptz NOT NULL,
    approved_at timestamptz,
    acts_at timestamptz,
    state text NOT NULL CHECK (state IN
        ('waiting', 'approved', 'applied', 'objected', 'withdrawn', 'expired')),
    objected_by uuid REFERENCES staff.person,
    -- A reference is no address that somebody could follow (STF-037).
    CHECK (ref !~* '(/|www[.])'),
    CHECK (expires_at > prepared_at AND expires_at <= prepared_at + interval '168 hours'),
    CHECK ((approved_at IS NULL) = (acts_at IS NULL)),
    CHECK (state NOT IN ('approved', 'applied') OR acts_at IS NOT NULL),
    CHECK (state <> 'objected' OR objected_by IS NOT NULL)
);
CREATE UNIQUE INDEX change_open ON staff.change (op, ref) WHERE state IN ('waiting', 'approved');
CREATE INDEX change_state ON staff.change (state, id);
CREATE INDEX change_waiting ON staff.change (expires_at) WHERE state = 'waiting';
SELECT kit.keep('staff.change', 'state');

-- One signature of one person over one content; a second key gives no second one.
CREATE TABLE staff.signature (
    cause_id uuid NOT NULL,
    change_id uuid NOT NULL REFERENCES staff.change,
    person_id uuid NOT NULL REFERENCES staff.person,
    content_hash bytea NOT NULL,
    credential_id uuid NOT NULL REFERENCES staff.credential,
    origin text NOT NULL CHECK (origin IN ('portal', 'console')),
    nonce bytea NOT NULL,
    authenticator_data bytea NOT NULL,
    client_data bytea NOT NULL,
    signature bytea NOT NULL,
    signed_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    void boolean NOT NULL DEFAULT false,
    PRIMARY KEY (change_id, person_id, content_hash)
);
CREATE INDEX signature_person ON staff.signature (person_id) WHERE NOT void;
SELECT kit.keep('staff.signature', 'state');

REVOKE INSERT, UPDATE ON staff.action, staff.change, staff.signature FROM staff_write;

-- Whether this person has, at this moment, the right to prepare or to sign this change.
CREATE FUNCTION staff.signer_right(c staff.change, p_person uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT staff.holds(p_person,
        CASE WHEN p_person = c.prepared_by THEN a.preparers ELSE a.signers END,
        NULL, NULL, c.amount_units, c.currency)
    FROM staff.action AS a WHERE a.op = c.op;
$$;

-- Whether one of these parties is the person as a customer (STF-015).
CREATE FUNCTION staff.own_record(p_parties uuid[], p_person uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM staff.person AS p
        WHERE p.id = p_person AND p.party_id = ANY (p_parties));
$$;

-- Whether the person concerned by the change stands behind this signature.
CREATE FUNCTION staff.concerned(c staff.change, p_person uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT staff.own_record(c.party_ids, p_person)
        OR (c.subject_id IS NOT NULL AND staff.same_human(c.subject_id, p_person)
            AND (p_person <> c.prepared_by OR c.op = 'staff.AssignRole'));
$$;

-- Why this person may not sign this change now.
CREATE FUNCTION staff.may_sign(c staff.change, p_person uuid) RETURNS text
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF c.id IS NULL OR c.state <> 'waiting' OR c.expires_at <= transaction_timestamp() THEN
        RETURN 'over';
    END IF;
    IF staff.concerned(c, p_person) THEN
        RETURN 'own';
    END IF;
    IF EXISTS (SELECT FROM staff.signature AS s WHERE s.change_id = c.id AND NOT s.void
            AND s.content_hash = sha256(c.signed_content)
            AND staff.same_human(s.person_id, p_person))
        OR (p_person <> c.prepared_by AND staff.same_human(c.prepared_by, p_person)) THEN
        RETURN 'same';
    END IF;
    IF NOT staff.signer_right(c, p_person) THEN
        RETURN 'right';
    END IF;
    -- The person who prepares signs first.
    IF p_person <> c.prepared_by AND NOT EXISTS (SELECT FROM staff.signature AS s
        WHERE s.change_id = c.id AND NOT s.void AND s.person_id = c.prepared_by
            AND s.content_hash = sha256(c.signed_content)) THEN
        RETURN 'first';
    END IF;
    RETURN 'ok';
END;
$$;

-- What still lacks. A signature counts only while its key, its person and the right stand.
CREATE FUNCTION staff.complete(c staff.change) RETURNS text
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    needed smallint;
    mine boolean;
    others bigint;
    console boolean;
BEGIN
    SELECT a.approvers INTO needed FROM staff.action AS a WHERE a.op = c.op;
    SELECT coalesce(bool_or(s.person_id = c.prepared_by), false),
        count(DISTINCT coalesce(p.party_id, p.id))
            FILTER (WHERE NOT staff.same_human(s.person_id, c.prepared_by)),
        coalesce(bool_or(s.origin = 'console' AND s.person_id <> c.prepared_by), false)
        INTO mine, others, console
    FROM staff.signature AS s
    JOIN staff.person AS p ON p.id = s.person_id AND p.state = 'active'
    JOIN staff.credential AS k ON k.id = s.credential_id AND k.state = 'active'
    WHERE s.change_id = c.id AND NOT s.void AND s.content_hash = sha256(c.signed_content)
        AND NOT staff.concerned(c, s.person_id) AND staff.signer_right(c, s.person_id);
    IF NOT mine OR (c.class >= 2 AND others < needed) THEN
        RETURN 'signatures';
    END IF;
    IF c.class >= 3 AND NOT console THEN
        RETURN 'console';
    END IF;
    RETURN 'ok';
END;
$$;

CREATE FUNCTION staff.guard_change() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a staff.action;
BEGIN
    IF TG_OP = 'INSERT' THEN
        SELECT x.* INTO a FROM staff.action AS x WHERE x.op = NEW.op;
        IF NEW.state <> 'waiting' OR NEW.acts_at IS NOT NULL OR a.op IS NULL
            OR NEW.class < (CASE NEW.effect WHEN 'loosens' THEN a.max_class ELSE a.min_class END)
            OR NEW.class > 4 THEN
            RAISE EXCEPTION 'a change begins waiting in its class' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.state NOT IN ('waiting', 'approved')
        OR (NEW.id, NEW.module, NEW.kind, NEW.op, NEW.ref, NEW.prepared_by, NEW.prepared_at,
            NEW.expires_at, NEW.subject_id)
            IS DISTINCT FROM (OLD.id, OLD.module, OLD.kind, OLD.op, OLD.ref, OLD.prepared_by,
            OLD.prepared_at, OLD.expires_at, OLD.subject_id)
        OR NEW.class < OLD.class THEN
        RAISE EXCEPTION 'the change cannot change so' USING ERRCODE = 'WC003';
    END IF;
    -- A changed content loses its signatures and begins again (STF-032).
    IF (NEW.content, NEW.signed_content, NEW.digest, NEW.effect, NEW.amount_units, NEW.currency,
            NEW.to_ref, NEW.party_ids) IS DISTINCT FROM (OLD.content, OLD.signed_content,
            OLD.digest, OLD.effect, OLD.amount_units, OLD.currency, OLD.to_ref, OLD.party_ids) THEN
        IF NEW.state <> 'waiting' OR NEW.acts_at IS NOT NULL THEN
            RAISE EXCEPTION 'a changed content waits again' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.state = OLD.state THEN
        IF (NEW.approved_at, NEW.acts_at) IS DISTINCT FROM (OLD.approved_at, OLD.acts_at) THEN
            RAISE EXCEPTION 'the waiting time does not change' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state = 'waiting' AND NEW.state = 'approved' THEN
        IF NEW.approved_at <> transaction_timestamp() OR staff.complete(NEW) <> 'ok'
            OR NEW.expires_at <= transaction_timestamp()
            OR NEW.acts_at < NEW.approved_at
                + (CASE WHEN NEW.class = 4 THEN interval '24 hours' ELSE interval '0' END) THEN
            RAISE EXCEPTION 'not approved so' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state = 'approved' AND NEW.state = 'applied' THEN
        -- Once, after the wait, within its life, with signers who still have the right.
        IF NEW.acts_at IS DISTINCT FROM OLD.acts_at OR OLD.acts_at > transaction_timestamp()
            OR transaction_timestamp() >= OLD.expires_at + (OLD.acts_at - OLD.approved_at)
            OR staff.complete(NEW) <> 'ok' THEN
            RAISE EXCEPTION 'the change cannot act' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NOT (NEW.state = 'objected' AND (OLD.state = 'waiting'
                OR OLD.acts_at > transaction_timestamp()))
        AND NOT (OLD.state = 'waiting' AND NEW.state IN ('withdrawn', 'expired'))
        AND NOT (OLD.state = 'approved' AND NEW.state = 'expired'
            AND transaction_timestamp() >= OLD.expires_at + (OLD.acts_at - OLD.approved_at)) THEN
        RAISE EXCEPTION 'no such step of a change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_change BEFORE INSERT OR UPDATE ON staff.change
    FOR EACH ROW EXECUTE FUNCTION staff.guard_change();
ALTER TABLE staff.change ENABLE ALWAYS TRIGGER guard_change;

CREATE FUNCTION staff.void_signatures() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE staff.signature SET void = true WHERE change_id = NEW.id AND NOT void;
    RETURN NULL;
END;
$$;
CREATE TRIGGER void_signatures AFTER UPDATE ON staff.change FOR EACH ROW
    WHEN (OLD.signed_content <> NEW.signed_content OR OLD.content <> NEW.content)
    EXECUTE FUNCTION staff.void_signatures();
ALTER TABLE staff.change ENABLE ALWAYS TRIGGER void_signatures;

CREATE FUNCTION staff.guard_signature() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    c staff.change;
    found text;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF OLD.void OR NOT NEW.void OR to_jsonb(NEW) - '{cause_id,void}'::text[]
            <> to_jsonb(OLD) - '{cause_id,void}'::text[] THEN
            RAISE EXCEPTION 'a signature only becomes void' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    SELECT x.* INTO c FROM staff.change AS x WHERE x.id = NEW.change_id FOR UPDATE;
    found := staff.may_sign(c, NEW.person_id);
    IF found <> 'ok' OR NEW.void OR NEW.content_hash <> sha256(c.signed_content)
        OR NOT EXISTS (SELECT FROM staff.credential AS k WHERE k.id = NEW.credential_id
            AND k.person_id = NEW.person_id AND k.state = 'active') THEN
        RAISE EXCEPTION 'this signature does not count: %', found USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_signature BEFORE INSERT OR UPDATE ON staff.signature
    FOR EACH ROW EXECUTE FUNCTION staff.guard_signature();
ALTER TABLE staff.signature ENABLE ALWAYS TRIGGER guard_signature;

-- Whether STF-012 voids the open signatures of this person.
CREATE FUNCTION staff.after_person_signatures() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE staff.signature AS s SET void = true FROM staff.change AS c
        WHERE s.person_id = NEW.id AND NOT s.void AND c.id = s.change_id
            AND c.state IN ('waiting', 'approved');
    RETURN NULL;
END;
$$;
CREATE TRIGGER after_person_signatures AFTER UPDATE OF state ON staff.person
    FOR EACH ROW WHEN (NEW.state IN ('suspended', 'left'))
    EXECUTE FUNCTION staff.after_person_signatures();
ALTER TABLE staff.person ENABLE ALWAYS TRIGGER after_person_signatures;

-- Opens a change. The class is the listed one, the higher where it loosens or where the module
-- says so. The same content of an open change gives that change; a changed content of the same
-- preparer loses the signatures.
-- `p_what` is the module, kind, operation and reference; the digest is made here.
CREATE FUNCTION staff.prepare(p_id uuid, p_what text[], p_content bytea, p_signed bytea,
    p_effect text, p_class smallint, p_amount bigint, p_currency text, p_to text, p_by uuid, p_at timestamptz, p_expires timestamptz,
    p_reason bytea, p_subject uuid, p_parties uuid[], OUT word text, OUT change_id uuid
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a staff.action;
    held staff.change;
    p_module text := p_what[1];
    p_kind text := p_what[2];
    p_op text := p_what[3];
    p_ref text := p_what[4];
    p_digest bytea := sha256(p_content);
BEGIN
    SELECT x.* INTO a FROM staff.action AS x WHERE x.op = p_op;
    IF a.op IS NULL THEN
        word := 'unlisted';
        RETURN;
    END IF;
    PERFORM pg_advisory_xact_lock(7373, hashtext(p_op || ' ' || p_ref));
    IF NOT staff.act(p_by, a.preparers) THEN
        word := 'right';
        RETURN;
    END IF;
    IF staff.own_record(p_parties, p_by) OR (p_op = 'staff.AssignRole'
        AND p_subject IS NOT NULL AND staff.same_human(p_subject, p_by)) THEN
        word := 'own';
        RETURN;
    END IF;
    SELECT x.* INTO held FROM staff.change AS x
        WHERE x.op = p_op AND x.ref = p_ref AND x.state IN ('waiting', 'approved') FOR UPDATE;
    IF held.id IS NOT NULL AND transaction_timestamp() >= held.expires_at
            + coalesce(held.acts_at - held.approved_at, interval '0') THEN
        UPDATE staff.change SET state = 'expired' WHERE id = held.id;
        held := NULL;
    END IF;
    IF held.id IS NULL THEN
        INSERT INTO staff.change (id, module, kind, op, ref, digest, content, signed_content,
            effect, class, amount_units, currency, to_ref, prepared_by, prepared_at,
            reason_sealed, subject_id, party_ids, expires_at, state)
        VALUES (p_id, p_module, p_kind, p_op, p_ref, p_digest, p_content, p_signed, p_effect,
            greatest(p_class, CASE p_effect WHEN 'loosens' THEN a.max_class ELSE a.min_class END),
            p_amount, p_currency, p_to, p_by, p_at, p_reason, p_subject, p_parties,
            p_expires, 'waiting');
        word := 'new';
        change_id := p_id;
        RETURN;
    END IF;
    change_id := held.id;
    IF held.module <> p_module OR held.prepared_by <> p_by THEN
        word := 'taken';
    ELSIF (held.digest, held.content, held.effect, held.amount_units, held.currency, held.to_ref)
            IS NOT DISTINCT FROM (p_digest, p_content, p_effect, p_amount, p_currency, p_to) THEN
        word := 'same';
    ELSE
        -- The signed bytes name the times of this change, which stay.
        UPDATE staff.change SET digest = p_digest, content = p_content, signed_content = p_signed,
            effect = p_effect, amount_units = p_amount, currency = p_currency, to_ref = p_to,
            party_ids = p_parties,
            class = greatest(class, p_class,
                CASE p_effect WHEN 'loosens' THEN a.max_class ELSE a.min_class END),
            state = 'waiting', approved_at = NULL, acts_at = NULL
            WHERE id = held.id;
        word := 'changed';
    END IF;
END;
$$;

-- Takes a signature that the module has checked, and approves the change when nothing lacks.
CREATE FUNCTION staff.sign(p_change uuid, p_person uuid, p_credential uuid, p_hash bytea,
    p_origin text, p_nonce bytea, p_authenticator bytea, p_client bytea, p_signature bytea,
    p_wait interval, OUT word text, OUT now_state text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    c staff.change;
BEGIN
    SELECT x.* INTO c FROM staff.change AS x WHERE x.id = p_change FOR UPDATE;
    word := staff.may_sign(c, p_person);
    IF word = 'ok' AND p_hash <> sha256(c.signed_content) THEN
        word := 'differs';
    END IF;
    IF word <> 'ok' THEN
        RETURN;
    END IF;
    INSERT INTO staff.signature (change_id, person_id, content_hash, credential_id, origin,
        nonce, authenticator_data, client_data, signature)
    VALUES (p_change, p_person, p_hash, p_credential, p_origin, p_nonce, p_authenticator,
        p_client, p_signature);
    PERFORM staff.act(p_person, a.preparers || a.signers) FROM staff.action AS a WHERE a.op = c.op;
    now_state := 'waiting';
    IF staff.complete(c) = 'ok' THEN
        UPDATE staff.change SET state = 'approved', approved_at = transaction_timestamp(),
            acts_at = transaction_timestamp() + CASE WHEN c.class = 4
                THEN greatest(p_wait, interval '24 hours') ELSE interval '0' END
            WHERE id = p_change;
        now_state := 'approved';
    END IF;
END;
$$;

-- One honest person who may sign, or one of the safety staff, ends a change (STF-034).
CREATE FUNCTION staff.object(p_change uuid, p_person uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    c staff.change;
BEGIN
    SELECT x.* INTO c FROM staff.change AS x WHERE x.id = p_change FOR UPDATE;
    IF c.id IS NULL THEN
        RETURN 'gone';
    END IF;
    IF NOT EXISTS (SELECT FROM staff.action AS a WHERE a.op = c.op
            AND staff.holds(p_person, a.signers || a.preparers, NULL, NULL, NULL, NULL))
        AND NOT EXISTS (SELECT FROM staff.person AS p WHERE p.id = p_person
            AND p.state = 'active' AND p.person_group = 'safety') THEN
        RETURN 'right';
    END IF;
    IF staff.own_record(c.party_ids, p_person) THEN
        RETURN 'own';
    END IF;
    -- Also a change whose life has passed and that nobody has marked yet (STF-036).
    IF c.state NOT IN ('waiting', 'approved')
        OR (c.state = 'approved' AND c.acts_at <= transaction_timestamp())
        OR transaction_timestamp() >= c.expires_at
            + coalesce(c.acts_at - c.approved_at, interval '0') THEN
        RETURN 'over';
    END IF;
    UPDATE staff.change SET state = 'objected', objected_by = p_person WHERE id = p_change;
    RETURN 'ok';
END;
$$;

CREATE FUNCTION staff.withdraw(p_change uuid, p_person uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    c staff.change;
BEGIN
    SELECT x.* INTO c FROM staff.change AS x WHERE x.id = p_change FOR UPDATE;
    IF c.id IS NULL THEN
        RETURN 'gone';
    END IF;
    IF c.prepared_by <> p_person THEN
        RETURN 'right';
    END IF;
    IF staff.own_record(c.party_ids, p_person) THEN
        RETURN 'own';
    END IF;
    IF c.state <> 'waiting' OR c.expires_at <= transaction_timestamp() THEN
        RETURN 'over';
    END IF;
    UPDATE staff.change SET state = 'withdrawn' WHERE id = p_change;
    RETURN 'ok';
END;
$$;

CREATE FUNCTION staff.expire_changes() RETURNS SETOF uuid
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE staff.change SET state = 'expired'
        WHERE (state = 'waiting' AND expires_at <= transaction_timestamp())
            OR (state = 'approved'
                AND transaction_timestamp() >= expires_at + (acts_at - approved_at))
    RETURNING id;
$$;

-- Lets an approved change of this module act, once (STF-030, STF-036). Not for a role to call:
-- only the functions that carry out the change use it.
CREATE FUNCTION staff.consume(p_op text, p_ref text, p_digest bytea, OUT word text,
    OUT change_id uuid
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    c staff.change;
BEGIN
    SELECT x.* INTO c FROM staff.change AS x WHERE x.op = p_op AND x.ref = p_ref
        AND x.module = 'staff' AND x.state IN ('waiting', 'approved') FOR UPDATE;
    change_id := c.id;
    IF c.id IS NULL THEN
        word := 'signatures';
    ELSIF c.digest <> p_digest THEN
        word := 'differs';
    ELSE
        word := staff.complete(c);
        IF word = 'ok' THEN
            word := CASE
                WHEN c.state = 'waiting' AND c.expires_at <= transaction_timestamp() THEN 'over'
                WHEN c.state = 'waiting' THEN 'signatures'
                WHEN c.acts_at > transaction_timestamp() THEN 'waiting'
                WHEN transaction_timestamp() >= c.expires_at + (c.acts_at - c.approved_at)
                    THEN 'over'
                ELSE 'ok' END;
        END IF;
    END IF;
    IF word = 'ok' THEN
        UPDATE staff.change SET state = 'applied' WHERE id = c.id;
    END IF;
END;
$$;

-- The one form of a text whose digest is signed: the text of a JSON array, in which two different
-- contents never give the same bytes. A control character in a value is refused.
CREATE FUNCTION staff.signed_text(p_parts jsonb) RETURNS text
LANGUAGE plpgsql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF jsonb_path_exists(p_parts,
            'strict $.** ? (@.type() == "string" && @ like_regex "[[:cntrl:]]")') THEN
        RAISE EXCEPTION 'a control character in a signed text' USING ERRCODE = 'WC003';
    END IF;
    RETURN p_parts::text;
END;
$$;

-- The texts are made here only, so that nothing else is ever applied.
CREATE FUNCTION staff.role_text(p_code text, p_rights text[]) RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT staff.signed_text(jsonb_build_array('role', p_code,
        to_jsonb(ARRAY(SELECT DISTINCT r FROM unnest(p_rights) AS r ORDER BY r))));
$$;

CREATE FUNCTION staff.assignment_text(p_person uuid, p_role text, p_units text[], p_places text[],
    p_step bigint, p_currency text, p_from date, p_until date
) RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT staff.signed_text(jsonb_build_array('assignment', p_person, p_role,
        to_jsonb(ARRAY(SELECT r FROM staff.role AS o, unnest(o.rights) AS r
            WHERE o.code = p_role ORDER BY r)),
        to_jsonb(p_units), to_jsonb(p_places), p_step, p_currency, p_from, p_until));
$$;

CREATE FUNCTION staff.put_role(p_code text, p_rights text[], p_ref text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found record;
BEGIN
    SELECT * INTO found FROM staff.consume('staff.PutRole', p_ref,
        sha256(convert_to(staff.role_text(p_code, p_rights), 'UTF8')));
    IF found.word <> 'ok' THEN
        RETURN found.word;
    END IF;
    INSERT INTO staff.role AS o (code, rights, change_id) VALUES (p_code, p_rights, found.change_id)
        ON CONFLICT (code) DO UPDATE SET rights = excluded.rights, version = o.version + 1,
            change_id = excluded.change_id;
    RETURN 'ok';
END;
$$;

-- The assignment has the ID of its change, so it stands at most once.
CREATE FUNCTION staff.assign(p_person uuid, p_role text, p_units text[], p_places text[],
    p_step bigint, p_currency text, p_from date, p_until date, p_ref text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found record;
    given text[];
BEGIN
    PERFORM FROM staff.person AS p WHERE p.id = p_person OR p.party_id =
        (SELECT q.party_id FROM staff.person AS q WHERE q.id = p_person)
        ORDER BY p.id FOR UPDATE;
    SELECT o.rights INTO given FROM staff.role AS o WHERE o.code = p_role;
    IF given IS NULL THEN
        RETURN 'gone';
    END IF;
    IF staff.conflicting(p_person, given) THEN
        RETURN 'conflict';
    END IF;
    SELECT * INTO found FROM staff.consume('staff.AssignRole', p_ref, sha256(convert_to(
        staff.assignment_text(p_person, p_role, p_units, p_places, p_step, p_currency, p_from,
            p_until), 'UTF8')));
    IF found.word <> 'ok' THEN
        RETURN found.word;
    END IF;
    INSERT INTO staff.assignment (id, person_id, role_code, rights, units, places, step_units,
        step_currency, from_date, until_date, change_id)
    VALUES (found.change_id, p_person, p_role, given, p_units, p_places, p_step, p_currency,
        p_from, p_until, found.change_id);
    INSERT INTO staff.assignment_right (assignment_id, person_id, right_name)
        SELECT found.change_id, p_person, r FROM unnest(given) AS r ORDER BY r;
    RETURN 'ok';
END;
$$;

GRANT EXECUTE ON FUNCTION staff.own_record(uuid[], uuid), staff.signed_text(jsonb), staff.role_text(text, text[]),
    staff.assignment_text(uuid, text, text[], text[], bigint, text, date, date)
    TO staff_write, staff_read;
GRANT EXECUTE ON FUNCTION
    staff.prepare(uuid, text[], bytea, bytea, text, smallint, bigint, text, text, uuid, timestamptz, timestamptz, bytea, uuid, uuid[]),
    staff.sign(uuid, uuid, uuid, bytea, text, bytea, bytea, bytea, bytea, interval),
    staff.object(uuid, uuid), staff.withdraw(uuid, uuid), staff.expire_changes(),
    staff.put_role(text, text[], text),
    staff.assign(uuid, text, text[], text[], bigint, text, date, date, text)
    TO staff_write;

INSERT INTO staff.action (op, min_class, max_class, preparers, signers, approvers) VALUES
    ('agent.DecideApplication', 2, 2, '{wallet.agent.review}', '{wallet.agent.approve}', 1),
    ('agent.DecideHandOver', 2, 2, '{wallet.agent.disputes}', '{wallet.agent.disputes}', 1),
    ('agent.SetAgentStatus', 2, 2, '{wallet.agent.suspend,wallet.agent.terminate}', '{wallet.agent.suspend}', 1),
    ('agent.Terminate', 2, 2, '{wallet.agent.suspend,wallet.agent.terminate}', '{wallet.agent.terminate}', 1),
    ('business.ResetAdministrator', 2, 2, '{wallet.business.reset}', '{wallet.business.reset}', 1),
    ('card.Cancel', 1, 1, '{wallet.card.manage}', '{wallet.card.manage}', 1),
    ('card.Replace', 1, 1, '{wallet.card.manage}', '{wallet.card.manage}', 1),
    ('card.Unblock', 2, 2, '{wallet.card.unblock}', '{wallet.card.unblock}', 1),
    ('config.Activate', 2, 4, '{wallet.config.activate,wallet.config.edit,wallet.pricing.approve}', '{wallet.config.approve,wallet.risk.approve_rules}', 1),
    ('config.SetFeature', 2, 2, '{wallet.config.emergency}', '{wallet.config.approve}', 1),
    ('config.SetInstitutionStatus', 3, 3, '{wallet.config.institution}', '{wallet.config.approve}', 1),
    ('config.Submit', 2, 4, '{wallet.config.activate,wallet.config.edit,wallet.pricing.approve}', '{wallet.config.approve,wallet.risk.approve_rules}', 1),
    ('connector.Resume', 3, 3, '{wallet.connector.operate}', '{wallet.connector.approve}', 1),
    ('connector.RotateCredential', 3, 3, '{wallet.connector.credential}', '{wallet.connector.approve}', 1),
    ('consent.DecidePrivacyRequest', 1, 2, '{wallet.consent.request}', '{wallet.consent.request}', 1),
    ('consent.LiftHold', 2, 2, '{wallet.consent.hold}', '{wallet.consent.hold}', 1),
    ('consent.PlaceHold', 1, 1, '{wallet.consent.hold}', '{wallet.consent.hold}', 1),
    ('consent.Withdraw', 1, 1, '{wallet.consent.withdraw}', '{wallet.consent.withdraw}', 1),
    ('guard.EndDestination', 1, 1, '{wallet.guard.destination}', '{wallet.guard.destination}', 1),
    ('guard.RegisterDestination', 3, 3, '{wallet.guard.destination}', '{wallet.guard.destination}', 1),
    ('identity.ConfirmPerson', 2, 2, '{wallet.identity.confirm_person}', '{wallet.identity.confirm_person}', 1),
    ('identity.DecideRecovery', 2, 2, '{wallet.identity.review}', '{wallet.identity.review}', 1),
    ('identity.SetConfirmer', 3, 3, '{wallet.identity.confirmers}', '{wallet.identity.confirmers}', 1),
    ('identity.StartRecovery', 1, 1, '{wallet.identity.recover}', '{wallet.identity.recover}', 1),
    ('identity.UnblockAccess', 2, 2, '{wallet.identity.unblock}', '{wallet.identity.unblock}', 1),
    ('lending.DecideApplication', 1, 2, '{wallet.lending.decide}', '{wallet.lending.decide}', 1),
    ('lending.DecideHardship', 2, 2, '{wallet.lending.hardship}', '{wallet.lending.hardship}', 1),
    ('lending.WriteOff', 2, 3, '{wallet.lending.writeoff}', '{wallet.lending.writeoff}', 1),
    ('market.DecidePartner', 2, 2, '{wallet.market.partner,wallet.market.review}', '{wallet.market.partner}', 1),
    ('market.ReviewVersion', 2, 2, '{wallet.market.partner,wallet.market.review}', '{wallet.market.review}', 1),
    ('merchant.DecideApplication', 2, 2, '{wallet.merchant.review}', '{wallet.merchant.approve}', 1),
    ('merchant.SetStatus', 2, 2, '{wallet.merchant.restrict}', '{wallet.merchant.restrict}', 1),
    ('message.SendAgain', 1, 1, '{wallet.message.resend}', '{wallet.message.resend}', 1),
    ('migration.AdvanceWave', 3, 3, '{wallet.migration.approve,wallet.migration.waves}', '{wallet.migration.waves}', 1),
    ('migration.ApproveRun', 3, 3, '{wallet.migration.approve,wallet.migration.waves}', '{wallet.migration.approve}', 1),
    ('migration.ConfirmDeletion', 3, 3, '{wallet.migration.approve,wallet.migration.finance,wallet.migration.leave}', '{wallet.migration.leave}', 1),
    ('migration.RollbackRun', 3, 3, '{wallet.migration.approve,wallet.migration.finance,wallet.migration.leave}', '{wallet.migration.approve}', 1),
    ('migration.SignOpeningBalances', 3, 3, '{wallet.migration.approve,wallet.migration.finance,wallet.migration.leave}', '{wallet.migration.finance}', 1),
    ('migration.StartFullExport', 3, 3, '{wallet.migration.leave}', '{wallet.migration.leave}', 1),
    ('movement.Cancel', 1, 1, '{wallet.movement.cancel}', '{wallet.movement.cancel}', 1),
    ('movement.Resolve', 2, 3, '{wallet.movement.resolve}', '{wallet.movement.resolve}', 1),
    ('movement.Reverse', 2, 3, '{wallet.movement.reverse}', '{wallet.movement.reverse}', 1),
    ('onboarding.ApproveDataReview', 1, 1, '{wallet.onboarding.approve_review}', '{wallet.onboarding.approve}', 1),
    ('onboarding.DecideApplication', 1, 2, '{wallet.onboarding.decide}', '{wallet.onboarding.approve}', 1),
    ('onboarding.LinkCustomer', 2, 2, '{wallet.onboarding.assist}', '{wallet.onboarding.assist}', 1),
    ('onboarding.RequestClosure', 2, 2, '{wallet.onboarding.close}', '{wallet.onboarding.close}', 1),
    ('ops.ApproveAdjustment', 2, 3, '{wallet.ops.adjust.approve,wallet.ops.adjust.prepare}', '{wallet.ops.adjust.approve}', 1),
    ('ops.PrepareAdjustment', 2, 3, '{wallet.ops.adjust.approve,wallet.ops.adjust.prepare}', '{wallet.ops.adjust.prepare}', 1),
    ('ops.RequestExport', 2, 3, '{wallet.ops.audit.export,wallet.ops.export,wallet.ops.export.approve,wallet.party.export}', '{wallet.ops.audit.export,wallet.ops.export,wallet.ops.export.approve,wallet.party.export}', 1),
    ('party.ChangePhone', 2, 2, '{wallet.party.edit}', '{wallet.party.edit}', 1),
    ('party.DecideNumberClaim', 2, 2, '{wallet.party.claim}', '{wallet.party.claim}', 1),
    ('party.Merge', 3, 3, '{wallet.party.merge}', '{wallet.party.merge}', 1),
    ('party.SetStatus', 2, 2, '{wallet.party.status}', '{wallet.party.status}', 1),
    ('party.Update', 2, 2, '{wallet.party.edit}', '{wallet.party.edit}', 1),
    ('pricing.ConfirmRate', 2, 4, '{wallet.pricing.rates}', '{wallet.pricing.approve}', 1),
    ('pricing.EnterRate', 2, 4, '{wallet.pricing.rates}', '{wallet.pricing.approve}', 1),
    ('pricing.GrantTemporaryLimit', 2, 2, '{wallet.pricing.exception}', '{wallet.pricing.exception}', 1),
    ('report.ApproveSubmission', 2, 2, '{wallet.report.regulatory.approve,wallet.report.regulatory.prepare}', '{wallet.report.regulatory.approve}', 1),
    ('report.PrepareSubmission', 2, 2, '{wallet.report.regulatory.approve,wallet.report.regulatory.prepare}', '{wallet.report.regulatory.prepare}', 1),
    ('risk.DecideCase', 1, 3, '{wallet.risk.aml,wallet.risk.decide,wallet.risk.insider,wallet.risk.screening}', '{wallet.risk.aml,wallet.risk.decide,wallet.risk.insider,wallet.risk.screening}', 1),
    ('risk.KeepAmount', 2, 2, '{wallet.risk.aml,wallet.risk.decide}', '{wallet.risk.aml,wallet.risk.decide}', 1),
    ('risk.ReleaseAmount', 2, 3, '{wallet.risk.aml,wallet.risk.decide}', '{wallet.risk.aml,wallet.risk.decide}', 1),
    ('savings.ReleaseDeceasedShare', 2, 3, '{wallet.savings.estate}', '{wallet.savings.estate}', 1),
    ('settlement.ApproveBatch', 2, 3, '{wallet.settlement.prepare}', '{wallet.settlement.approve}', 1),
    ('settlement.ImportStatement', 3, 3, '{wallet.settlement.import}', '{wallet.settlement.approve}', 1),
    ('settlement.PayCounterparty', 3, 3, '{wallet.settlement.prepare}', '{wallet.settlement.approve}', 1),
    ('settlement.PayOutNow', 2, 3, '{wallet.settlement.prepare}', '{wallet.settlement.approve}', 1),
    ('settlement.ResolveException', 2, 3, '{wallet.settlement.prepare}', '{wallet.settlement.approve}', 1),
    ('staff.ApproveEmergency', 3, 3, '{wallet.staff.emergency_request}', '{wallet.staff.emergency_approve}', 2),
    ('staff.AssignRole', 4, 4, '{wallet.staff.rights}', '{wallet.staff.rights}', 1),
    ('staff.PutClient', 4, 4, '{wallet.staff.clients}', '{wallet.staff.clients}', 1),
    ('staff.PutRole', 4, 4, '{wallet.staff.rights}', '{wallet.staff.rights}', 1),
    ('support.AnswerComplaint', 1, 1, '{wallet.support.complaints}', '{wallet.support.complaints}', 1),
    ('support.BookProvisionalCredit', 1, 2, '{wallet.support.credit}', '{wallet.support.credit}', 1),
    ('support.Compensate', 1, 2, '{wallet.support.compensate}', '{wallet.support.compensate}', 1),
    ('support.DecideDispute', 1, 2, '{wallet.support.disputes}', '{wallet.support.approve}', 1),
    ('trust.LiftEmergencyStop', 2, 2, '{wallet.trust.lift}', '{wallet.trust.lift}', 1);
