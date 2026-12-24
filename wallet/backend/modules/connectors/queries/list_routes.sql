SELECT jsonb_strip_nulls(jsonb_build_object('connectorId', r.connector_id,
    'available', r.use = 'active' AND h.state IN ('healthy', 'degraded'),
    'currencies', (SELECT coalesce(jsonb_agg(DISTINCT c.key), '[]')
        FROM connector.operation AS o, jsonb_each(o.amounts) AS c
        WHERE o.connector_id = r.connector_id),
    'largestAmounts', (SELECT coalesce(jsonb_agg(jsonb_build_object('currencyCode', m.code,
            'minorUnits', m.largest) ORDER BY m.code), '[]')
        FROM (SELECT c.key AS code, max(c.value::bigint)::text AS largest
            FROM connector.operation AS o, jsonb_each_text(o.amounts) AS c
            WHERE o.connector_id = r.connector_id GROUP BY c.key) AS m),
    'operations', (SELECT coalesce(jsonb_agg(jsonb_build_object('name', o.name,
            'enquiry', 'CONNECTOR_ENQUIRY_KIND_' || upper(o.enquiry),
            'expectedDuration', ceil(o.expected_ms / 1000.0)::bigint || ' s')
            ORDER BY o.name), '[]')
        FROM connector.operation AS o WHERE o.connector_id = r.connector_id)))::text
FROM connector.registration AS r JOIN connector.health AS h USING (connector_id)
WHERE r.types @> ARRAY[$1]::text[] AND r.use IN ('active', 'draining')
ORDER BY r.connector_id
LIMIT 100
