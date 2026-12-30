-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What a program may see of the applied migrations, to compare them with those it was built
-- with (ARC-042): number, name and hash of the file, nothing of causes or of data. Each module
-- has the function in its own schema, for its reading role.

CREATE FUNCTION kit.equip_applied(module text) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    EXECUTE format($sql$
        CREATE FUNCTION %1$I.kit_applied_migrations()
        RETURNS TABLE (number integer, name text, hash bytea)
        LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS
        'SELECT m.number, m.name, m.hash FROM kit.migrations AS m ORDER BY m.number';
        GRANT EXECUTE ON FUNCTION %1$I.kit_applied_migrations() TO %2$I;
    $sql$, module, module || '_read');
END;
$$;

SELECT kit.equip_applied(name) FROM kit.modules;
