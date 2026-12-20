SELECT d.source_instance,
       d.target_instance,
       x.name,
       c.name,
       it.name,
       p.relative_path
FROM resource_dependencies d
    LEFT JOIN xml_names x ON d.source_instance = x.instance
    LEFT JOIN class_names c ON x.class_name_id = c.class_name_id
    LEFT JOIN instance_types it ON x.instance_type_id = it.instance_type_id
    LEFT JOIN packages p ON x.package_id = p.package_id
WHERE d.target_instance = ?
