-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- GRD-062. A proof with a name or an account number stands in the chain only sealed with a key of
-- the key service; of a payout account a notice holds the keyed hash and the last four characters.
-- Nothing is in use yet: what was written before is not moved.

ALTER TABLE guard.journal ADD CONSTRAINT sealed CHECK (
    register NOT IN ('mandate', 'destination')
    OR substring(proof FROM 5 FOR 8) = convert_to('sealed1:', 'UTF8'));

ALTER TABLE guard.notice
    ADD COLUMN to_mac bytea CHECK (octet_length(to_mac) = 32),
    ADD COLUMN last_four text CHECK (octet_length(last_four) = 4),
    ADD CONSTRAINT account CHECK (state = 'ended'
        OR (to_mac IS NOT NULL AND last_four IS NOT NULL));

DROP FUNCTION guard.tell(text, text, text, text, bigint);
-- An end keeps what the entry that registered the destination said, where there is one.
CREATE FUNCTION guard.tell(dest text, whose text, way text, now_is text, at bigint, mac bytea,
    tail text) RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    PERFORM 1 FROM guard.head FOR UPDATE;
    INSERT INTO guard.notice (destination, owner, exit, state, at, to_mac, last_four)
    SELECT dest, coalesce(whose, n.owner), coalesce(way, n.exit), now_is, at,
        coalesce(mac, n.to_mac), coalesce(tail, n.last_four)
    FROM (SELECT) one LEFT JOIN LATERAL (SELECT m.owner, m.exit, m.to_mac, m.last_four
        FROM guard.notice m WHERE m.destination = dest AND m.state = 'registered'
        ORDER BY m.n DESC LIMIT 1) n ON true;
END
$$;

REVOKE ALL ON FUNCTION guard.tell(text, text, text, text, bigint, bytea, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION guard.tell(text, text, text, text, bigint, bytea, text) TO wallet_guard;
