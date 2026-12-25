-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What the damage report reads (SAF-050 to 052): which part changed which table, when the
-- watch learnt it, and the time of each root.
CREATE TABLE watch.change_row (
    n bigserial PRIMARY KEY,
    table_name text NOT NULL,
    kind text NOT NULL,
    part text,
    movement uuid,
    at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX change_row_part ON watch.change_row (part, at);
CREATE INDEX change_row_at ON watch.change_row (at);
CREATE INDEX record_at ON watch.record (received_at);
CREATE INDEX record_part ON watch.record (part, received_at);
CREATE INDEX record_instance ON watch.record (instance, received_at);
CREATE INDEX record_build ON watch.record (build, received_at);
CREATE INDEX record_principal ON watch.record (principal, received_at);
CREATE INDEX record_key ON watch.record (op, received_at) WHERE kind = 'key';
CREATE INDEX finding_time ON watch.finding (found_at);
ALTER TABLE watch.root ADD COLUMN at timestamptz NOT NULL DEFAULT clock_timestamp();

GRANT SELECT, INSERT ON watch.change_row TO wallet_watch;
GRANT USAGE ON SEQUENCE watch.change_row_n_seq TO wallet_watch;
