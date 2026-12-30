UPDATE agents.agent SET prepared_by = prepared_by || string_to_array($2, ',')
WHERE row_id = $1 AND state IN ('applied', 'checking')
