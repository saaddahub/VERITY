-- A game the scan found uninstalled but that has recorded sessions stays for
-- its history, hidden from the library; a reinstall clears the mark.
ALTER TABLE games ADD COLUMN removed_utc TEXT;
