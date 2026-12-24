-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Orders of a level, what a part needs to check a lift itself, and every reaction of §15.

-- An order is signed again each time it is handed out, so that a part that starts late can
-- read the first one.
ALTER TABLE watch.stop_order
    ADD COLUMN restriction text CHECK (restriction IN ('stop', 'tighten')),
    ADD COLUMN level text CHECK (level IN ('normal', 'tightened', 'safe', 'read_only', 'closed')),
    ADD COLUMN until_ms bigint,
    ADD COLUMN first_signature bytea,
    ADD COLUMN second_signature bytea,
    ADD CONSTRAINT lift_has_its_signatures CHECK (
        action <> 'lift' OR (first_signature IS NOT NULL AND second_signature IS NOT NULL)),
    ADD CONSTRAINT level_only_for_the_cell CHECK ((level IS NOT NULL) = (scope = 'cell'));

ALTER TABLE watch.finding ADD COLUMN handled boolean NOT NULL DEFAULT false;
CREATE INDEX finding_open ON watch.finding (id) WHERE NOT handled;
CREATE INDEX finding_recent ON watch.finding (kind, found_at);

-- What a reaction asks of the machines and of staff, until it is done.
CREATE TABLE watch.action (
    id bigserial PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('replace', 'replace_keep_memory', 'cut_off',
        'withdraw_role', 'halve_rate', 'call_staff')),
    subject text NOT NULL,
    done boolean NOT NULL DEFAULT false,
    UNIQUE (kind, subject)
);
CREATE INDEX action_open ON watch.action (id) WHERE NOT done;

-- Set at the installation: the exit that a connector serves, the signed profile of a part, and
-- connectors whose inbound money no longer counts without the word of the bank.
CREATE TABLE watch.connector_exit (connector text PRIMARY KEY, exit text NOT NULL);
CREATE TABLE watch.profile (
    part text, kind text CHECK (kind IN ('read', 'key')), per_minute bigint NOT NULL,
    PRIMARY KEY (part, kind)
);
CREATE TABLE watch.connector_blocked (connector text PRIMARY KEY);
-- When the watch got it: a part cannot escape a comparison by the time that it writes.
ALTER TABLE watch.record ADD COLUMN received_at timestamptz NOT NULL DEFAULT clock_timestamp();
CREATE INDEX record_recent ON watch.record (kind, received_at);

CREATE OR REPLACE VIEW watch.counted AS
    SELECT m.id,
           m.verdict = 'proven'
           AND (m.connector IS NULL OR m.confirmed OR (
               NOT EXISTS (SELECT 1 FROM watch.connector_blocked b WHERE b.connector = m.connector)
               AND m.amount <= (SELECT value FROM watch.setting WHERE name = 'inbound_single')
               AND (SELECT sum(o.amount) FROM watch.movement o
                    WHERE o.connector = m.connector AND NOT o.confirmed AND o.verdict = 'proven'
                      AND o.arrived <= m.arrived)
                   < (SELECT value FROM watch.setting WHERE name = 'inbound_open')))
           AND (NOT m.ussd
               OR m.arrived_at + (SELECT value FROM watch.setting WHERE name = 'ussd_settle_ms')
                   * interval '1 ms' <= clock_timestamp()
               OR (SELECT count(*) FROM watch.movement u
                   WHERE u.ussd AND u.arrived_at > m.arrived_at - interval '1 hour'
                     AND u.arrived_at <= m.arrived_at)
                   <= (SELECT value FROM watch.setting WHERE name = 'ussd_hour_limit')) AS counts
    FROM watch.movement m;

GRANT SELECT ON watch.connector_exit, watch.profile TO wallet_watch;
GRANT SELECT, INSERT ON watch.action, watch.connector_blocked TO wallet_watch;
GRANT UPDATE (done) ON watch.action TO wallet_watch;
GRANT UPDATE (handled) ON watch.finding TO wallet_watch;
GRANT USAGE ON SEQUENCE watch.action_id_seq TO wallet_watch;
