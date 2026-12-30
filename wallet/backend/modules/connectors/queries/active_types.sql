SELECT DISTINCT t.kind FROM connector.registration AS r, unnest(r.types) AS t (kind)
WHERE r.use = 'active'
ORDER BY t.kind
LIMIT 100
