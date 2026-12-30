-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What the watch reads beside the permits: alarms and notices. Both are only added to, and only
-- through the functions below. They hold no name, phone or account number (GRD-062).

CREATE TABLE guard.alarm (
    n      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    part   text NOT NULL CHECK (char_length(part) BETWEEN 1 AND 200),
    reason text NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 100),
    at     bigint NOT NULL
);

-- The notice `guard.destinationChanged`, for the part that knows the owner's addresses.
CREATE TABLE guard.notice (
    n           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    destination text NOT NULL,
    owner       text,
    exit        text,
    state       text NOT NULL CHECK (state IN ('registered', 'ended')),
    at          bigint NOT NULL,
    CHECK (state = 'ended' OR (owner IS NOT NULL AND exit IS NOT NULL))
);
CREATE INDEX notice_destination ON guard.notice (destination, n);

-- The head is held, so that numbers appear in their order and a reader misses none.
CREATE FUNCTION guard.raise_alarm(part text, reason text, at bigint) RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    PERFORM 1 FROM guard.head FOR UPDATE;
    INSERT INTO guard.alarm (part, reason, at) VALUES (part, reason, at);
END
$$;

-- A stored refusal that is a sign of a break-in cannot be stored without its alarm. Only the
-- engine asks for permits.
CREATE FUNCTION guard.alarm_of_permit() RETURNS trigger
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    PERFORM guard.raise_alarm('engine', NEW.result, NEW.at);
    RETURN NULL;
END
$$;
CREATE TRIGGER alarm_of_permit AFTER INSERT ON guard.permit
    FOR EACH ROW WHEN (NEW.result IN ('EVIDENCE_INVALID', 'CONTENT_DIFFERS', 'ALREADY_USED',
        'NOT_OWNER', 'INSTRUCTION_INVALID', 'CLASS_NOT_ALLOWED'))
    EXECUTE FUNCTION guard.alarm_of_permit();

-- An end keeps the owner of the entry that registered the destination, where there is one.
CREATE FUNCTION guard.tell(dest text, whose text, way text, now_is text, at bigint) RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    PERFORM 1 FROM guard.head FOR UPDATE;
    INSERT INTO guard.notice (destination, owner, exit, state, at)
    SELECT dest, coalesce(whose, n.owner), coalesce(way, n.exit), now_is, at
    FROM (SELECT) one LEFT JOIN LATERAL (SELECT m.owner, m.exit FROM guard.notice m
        WHERE m.destination = dest AND m.state = 'registered' ORDER BY m.n DESC LIMIT 1) n ON true;
END
$$;

GRANT SELECT ON guard.alarm, guard.notice TO wallet_guard;
REVOKE ALL ON ALL FUNCTIONS IN SCHEMA guard FROM PUBLIC;
GRANT EXECUTE ON FUNCTION guard.raise_alarm(text, text, bigint),
    guard.tell(text, text, text, text, bigint) TO wallet_guard;
