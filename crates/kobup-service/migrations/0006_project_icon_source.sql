-- icon_version busts caches when the icon changes; icon_custom marks one an admin uploaded, which
-- icons extracted from APKs must not replace.
ALTER TABLE projects ADD COLUMN icon_version TEXT;
ALTER TABLE projects ADD COLUMN icon_custom INTEGER NOT NULL DEFAULT 0;
UPDATE projects SET icon_custom = 1 WHERE icon_path IS NOT NULL;
