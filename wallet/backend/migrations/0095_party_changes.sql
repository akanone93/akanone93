-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Changes of fields and their history (PTY-050 to PTY-054).

ALTER TABLE party.party ADD COLUMN tax_residence bytea, ADD COLUMN tax_number bytea;
ALTER TABLE party.history ADD COLUMN seq bigint GENERATED ALWAYS AS IDENTITY,
    ADD COLUMN evidence bytea;
CREATE INDEX history_by_seq ON party.history (party_id, seq);

CREATE FUNCTION party.clear_tax() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'erased' THEN
        NEW.tax_residence := NULL;
        NEW.tax_number := NULL;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER party_clear_tax BEFORE UPDATE ON party.party
    FOR EACH ROW EXECUTE FUNCTION party.clear_tax();
ALTER TABLE party.party ENABLE ALWAYS TRIGGER party_clear_tax;

-- What is null stays. The answer is the new version, or null when the version sent is old.
CREATE FUNCTION party.update_party(
    p_id uuid, p_etag bigint, p_language text, p_segment text, p_residence bytea,
    p_dob bytea, p_precision text, p_dob_hash bytea, p_gender bytea, p_tax_residence bytea,
    p_tax_number bytea, p_findable boolean) RETURNS bigint
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE party.party SET language = coalesce(p_language, language),
            segment = coalesce(p_segment, segment),
            residence = coalesce(p_residence, residence), dob = coalesce(p_dob, dob),
            birth_precision = coalesce(p_precision, birth_precision),
            dob_hash = coalesce(p_dob_hash, dob_hash), gender = coalesce(p_gender, gender),
            tax_residence = coalesce(p_tax_residence, tax_residence),
            tax_number = coalesce(p_tax_number, tax_number),
            findable = coalesce(p_findable, findable), etag = etag + 1
        WHERE id = p_id AND state IN ('prospect', 'active', 'restricted')
            AND (p_etag IS NULL OR etag = p_etag)
        RETURNING etag;
$$;

CREATE FUNCTION party.put_name(
    p_id uuid, p_script text, p_given bytea, p_fathers bytea, p_grandfathers bytea,
    p_family bytea, p_display bytea, p_preferred bytea, p_verified boolean, p_source text)
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO party.name (party_id, script, given, fathers, grandfathers, family, display,
            preferred, verified, source)
        VALUES (p_id, p_script, p_given, p_fathers, p_grandfathers, p_family, p_display,
            p_preferred, p_verified, p_source)
        ON CONFLICT (party_id, script) DO UPDATE SET given = excluded.given,
            fathers = excluded.fathers, grandfathers = excluded.grandfathers,
            family = excluded.family, display = excluded.display,
            preferred = excluded.preferred, verified = excluded.verified,
            source = excluded.source;
$$;

CREATE FUNCTION party.set_name_parts(p_id uuid, p_hashes bytea[]) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    DELETE FROM party.name_part WHERE party_id = p_id AND part_hash <> ALL (p_hashes);
    INSERT INTO party.name_part (party_id, part_hash)
        SELECT DISTINCT p_id, h FROM unnest(p_hashes) AS h
        ON CONFLICT (party_id, part_hash) DO NOTHING;
$$;

CREATE FUNCTION party.put_organisation(
    p_id uuid, p_legal bytea, p_trade bytea, p_number bytea, p_hash bytea, p_form text,
    p_date bytea, p_activity text, p_verified boolean, p_source text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE party.organisation SET legal_name = p_legal, trade_name = p_trade,
            registration_number = p_number, registration_hash = p_hash, legal_form = p_form,
            registration_date = p_date, activity_code = p_activity, verified = p_verified,
            source = p_source
        WHERE party_id = p_id;
$$;

CREATE FUNCTION party.add_history(
    p_id uuid, p_fields text[], p_olds bytea[], p_source text, p_actor text,
    p_evidence bytea) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO party.history (party_id, field, old_value, source, actor, evidence)
        SELECT p_id, u.f, u.o, p_source, p_actor, p_evidence
        FROM unnest(p_fields, p_olds) AS u (f, o);
$$;

REVOKE EXECUTE ON FUNCTION
    party.update_party(uuid, bigint, text, text, bytea, bytea, text, bytea, bytea, bytea,
        bytea, boolean),
    party.put_name(uuid, text, bytea, bytea, bytea, bytea, bytea, bytea, boolean, text),
    party.set_name_parts(uuid, bytea[]),
    party.put_organisation(uuid, bytea, bytea, bytea, bytea, text, bytea, text, boolean, text),
    party.add_history(uuid, text[], bytea[], text, text, bytea) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    party.update_party(uuid, bigint, text, text, bytea, bytea, text, bytea, bytea, bytea,
        bytea, boolean),
    party.put_name(uuid, text, bytea, bytea, bytea, bytea, bytea, bytea, boolean, text),
    party.set_name_parts(uuid, bytea[]),
    party.put_organisation(uuid, bytea, bytea, bytea, bytea, text, bytea, text, boolean, text),
    party.add_history(uuid, text[], bytea[], text, text, bytea) TO party_write;
