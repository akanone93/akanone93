INSERT INTO connector.operation (connector_id, name, kind, main, enquiry, consent, purposes,
    per_minute, amounts, timeout_ms, not_found_after_ms, kept_for_ms, expected_ms)
SELECT $1, o.name, o.kind, o.main, o.enquiry, o.consent,
    ARRAY(SELECT jsonb_array_elements_text(o.purposes)), o.per_minute, o.amounts, o.timeout_ms,
    o.not_found_after_ms, o.kept_for_ms, o.expected_ms
FROM jsonb_to_recordset($2::text::jsonb) AS o (name text, kind text, main boolean, enquiry text,
    consent boolean, purposes jsonb, per_minute integer, amounts jsonb, timeout_ms bigint,
    not_found_after_ms bigint, kept_for_ms bigint, expected_ms bigint)
