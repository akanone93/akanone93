-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- How many persons one physical phone serves (IDN-044). The identifier comes from the platform
-- and can only take away: once set it stays, and no phone serves more than five persons.

CREATE FUNCTION identity.guard_persons() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND OLD.platform_device_id IS NOT NULL
        AND NEW.platform_device_id IS DISTINCT FROM OLD.platform_device_id THEN
        RAISE EXCEPTION 'the phone keeps its identifier' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.platform_device_id IS NOT NULL AND NEW.state <> 'removed' THEN
        PERFORM pg_advisory_xact_lock(hashtextextended(NEW.platform_device_id, 0));
        IF (SELECT count(DISTINCT d.party_id) FROM identity.device AS d
                WHERE d.platform_device_id = NEW.platform_device_id
                    AND d.party_id <> NEW.party_id AND d.state <> 'removed') >= 5 THEN
            RAISE EXCEPTION 'too many persons' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_persons BEFORE INSERT OR UPDATE ON identity.device
    FOR EACH ROW EXECUTE FUNCTION identity.guard_persons();
ALTER TABLE identity.device ENABLE ALWAYS TRIGGER guard_persons;
CREATE INDEX device_by_platform ON identity.device (platform_device_id)
    WHERE state <> 'removed';

-- Whether the physical phone still has room for the person of this row. It is volatile: it
-- counts after the lock, so that two persons at the same moment count each other.
CREATE FUNCTION identity.has_room(phone uuid, platform text, most integer) RETURNS boolean
LANGUAGE plpgsql VOLATILE SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(hashtextextended(platform, 0));
    RETURN (SELECT count(DISTINCT d.party_id) FROM identity.device AS d
        WHERE d.platform_device_id = platform AND d.state <> 'removed'
            AND d.party_id <> (SELECT o.party_id FROM identity.device AS o WHERE o.id = phone)
    ) < most;
END;
$$;
GRANT EXECUTE ON FUNCTION identity.has_room(uuid, text, integer) TO identity_write;
