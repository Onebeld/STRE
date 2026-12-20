SELECT x.instance,
       x.name,
       COALESCE(c.name, ''),
       COALESCE(it.name, ''),
       COALESCE(p.relative_path, '')
FROM xml_names x 
    LEFT JOIN class_names c ON x.class_name_id = c.class_name_id 
    LEFT JOIN instance_types it ON x.instance_type_id = it.instance_type_id 
    LEFT JOIN packages p ON x.package_id = p.package_id