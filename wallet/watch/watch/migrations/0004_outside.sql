-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What comes from outside the cell: the sessions of the operator of USSD (SAF-018). The limit of
-- payments from USSD in an hour is the signed profile; without one it is zero, so that money
-- from every payment typed on a line waits `watch.ussdSettle`.
INSERT INTO watch.setting VALUES
    ('ussd_delivered', 0), ('ussd_hour_limit', 0), ('ussd_settle_ms', 1800000);

CREATE TABLE watch.ussd_session (session text PRIMARY KEY);
-- Up to which time the operator's lists are complete.
INSERT INTO watch.counter VALUES ('ussd_complete_ms', 0);

ALTER TABLE watch.movement ADD COLUMN ussd boolean NOT NULL DEFAULT false;
CREATE INDEX movement_ussd ON watch.movement (arrived_at) WHERE ussd;

CREATE OR REPLACE VIEW watch.counted AS
    SELECT m.id,
           m.verdict = 'proven'
           AND (m.connector IS NULL OR m.confirmed OR (
               m.amount <= (SELECT value FROM watch.setting WHERE name = 'inbound_single')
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

GRANT SELECT, INSERT ON watch.ussd_session TO wallet_watch;
GRANT UPDATE (ussd) ON watch.movement TO wallet_watch;
