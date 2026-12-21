-- Subcategories inherit their parent category's color.
UPDATE categories child
SET color = parent.color
FROM categories parent
WHERE child.parent_id = parent.id
  AND child.color <> parent.color;
