SELECT x.name, COALESCE(c.name, '')
FROM xml_names x
         LEFT JOIN class_names c ON x.class_name_id = c.class_name_id
WHERE x.instance = ?