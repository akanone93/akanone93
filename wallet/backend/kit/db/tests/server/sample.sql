-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Two modules and three parts for the tests.
SELECT kit.add_module('sample'), kit.add_module('other');
SELECT kit.add_part('part_one', '{sample,other}', '{}'),
    kit.add_part('part_two', '{other}', '{}'),
    kit.add_part('part_reader', '{}', '{sample}');

CREATE TABLE sample.items (
    id uuid PRIMARY KEY,
    label text NOT NULL CONSTRAINT items_label_once UNIQUE,
    amount bigint NOT NULL CONSTRAINT items_amount_not_below_zero CHECK (amount >= 0),
    cause_id uuid NOT NULL
);
SELECT kit.keep('sample.items', 'state');

CREATE TABLE sample.moves (
    id uuid PRIMARY KEY,
    item_id uuid NOT NULL REFERENCES sample.items (id),
    amount bigint NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('sample.moves', 'history');

CREATE TABLE sample.events (
    id uuid PRIMARY KEY,
    subject uuid NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('sample.events', 'history');

CREATE TABLE sample.keys (id uuid PRIMARY KEY, cause_id uuid NOT NULL);
SELECT kit.keep('sample.keys', 'passing');

CREATE TABLE other.items (id uuid PRIMARY KEY, amount bigint NOT NULL, cause_id uuid NOT NULL);
SELECT kit.keep('other.items', 'state');

CREATE FUNCTION sample.fail_with(code text) RETURNS bigint LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'as asked' USING ERRCODE = code;
END;
$$;
CREATE FUNCTION sample.rest_for(milliseconds bigint) RETURNS bigint LANGUAGE plpgsql AS $$
BEGIN
    PERFORM pg_sleep_for(make_interval(secs => milliseconds / 1000.0));
    RETURN milliseconds;
END;
$$;
GRANT EXECUTE ON FUNCTION sample.fail_with(text), sample.rest_for(bigint) TO sample_write;
