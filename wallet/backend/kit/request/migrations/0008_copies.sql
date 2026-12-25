-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What a part keeps to check the passes of persons itself (ARC-087, IDN-054): the keys of
-- phones and browsers, the sessions that have ended, and when the copy was last complete.
-- Without a complete copy every call for a person is refused. The role that serves calls only
-- reads: the right to write comes with the job that checks and keeps the lists.

CREATE FUNCTION kit.equip_copies(module text) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    EXECUTE format($sql$
        CREATE TABLE %1$I.kit_copy_state (
            one boolean PRIMARY KEY CHECK (one),
            as_of timestamptz NOT NULL,
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_copy_state IS 'Up to when the copy is complete.';
        CREATE TABLE %1$I.kit_copy_ended (
            session uuid PRIMARY KEY,
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_copy_ended IS 'Sessions that have ended.';
        CREATE TABLE %1$I.kit_copy_keys (
            thumbprint bytea PRIMARY KEY CHECK (octet_length(thumbprint) = 32),
            public bytea NOT NULL CHECK (octet_length(public) = 65),
            ended boolean NOT NULL DEFAULT false,
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_copy_keys IS 'Keys that sign passes.';
        SELECT kit.keep('%1$I.kit_copy_state', 'state');
        SELECT kit.keep('%1$I.kit_copy_ended', 'history');
        SELECT kit.keep('%1$I.kit_copy_keys', 'state');
        REVOKE INSERT, UPDATE ON %1$I.kit_copy_state, %1$I.kit_copy_keys FROM %2$I;
        REVOKE INSERT ON %1$I.kit_copy_ended FROM %2$I;
    $sql$, module, module || '_write');
END;
$$;

SELECT kit.equip_copies(name) FROM kit.modules;
