SELECT i.id FROM connector.open_item AS i WHERE i.id = ANY($1) ORDER BY i.id FOR UPDATE
