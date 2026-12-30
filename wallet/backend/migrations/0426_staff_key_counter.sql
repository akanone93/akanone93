-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The counter of a security key (WebAuthn signature counter). A key that counts gives a higher
-- number at every use; a number that does not rise means a copy of the key or a repeat. A key
-- that does not count gives 0 always.

ALTER TABLE staff.credential ADD COLUMN sign_count bigint NOT NULL DEFAULT 0
    CHECK (sign_count BETWEEN 0 AND 4294967295);

CREATE FUNCTION staff.guard_sign_count() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.sign_count < OLD.sign_count THEN
        RAISE EXCEPTION 'the counter of a key never goes back' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_sign_count BEFORE UPDATE ON staff.credential
    FOR EACH ROW EXECUTE FUNCTION staff.guard_sign_count();
ALTER TABLE staff.credential ENABLE ALWAYS TRIGGER guard_sign_count;

-- Takes the counter of a checked signature; false if it did not rise.
CREATE FUNCTION staff.count_key(p_key uuid, p_count bigint) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE staff.credential SET sign_count = p_count
        WHERE id = p_key AND (p_count > sign_count OR (p_count = 0 AND sign_count = 0));
    RETURN FOUND;
END;
$$;
REVOKE EXECUTE ON FUNCTION staff.count_key(uuid, bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION staff.count_key(uuid, bigint) TO staff_write;
