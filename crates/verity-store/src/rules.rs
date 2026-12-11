//! Stored process rules. The store keeps the JSON; the service checks it.

use rusqlite::{params, OptionalExtension};

use crate::{utc_now, Store, StoreError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRow {
    pub id: i64,
    pub enabled: bool,
    pub body: String,
}

impl Store {
    pub fn rules(&self) -> Result<Vec<RuleRow>, StoreError> {
        let mut st = self
            .conn
            .prepare("SELECT id, enabled, body FROM rules ORDER BY id")?;
        let rows = st.query_map([], |r| {
            Ok(RuleRow {
                id: r.get(0)?,
                enabled: r.get::<_, i64>(1)? != 0,
                body: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn rule(&self, id: i64) -> Result<Option<RuleRow>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, enabled, body FROM rules WHERE id = ?1",
                [id],
                |r| {
                    Ok(RuleRow {
                        id: r.get(0)?,
                        enabled: r.get::<_, i64>(1)? != 0,
                        body: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    /// Inserts (id None) or replaces a rule; returns its id.
    pub fn put_rule(
        &mut self,
        id: Option<i64>,
        enabled: bool,
        body: &str,
    ) -> Result<i64, StoreError> {
        match id {
            None => {
                self.conn.execute(
                    "INSERT INTO rules (enabled, body, updated_utc) VALUES (?1, ?2, ?3)",
                    params![enabled, body, utc_now()],
                )?;
                Ok(self.conn.last_insert_rowid())
            }
            Some(id) => {
                let n = self.conn.execute(
                    "UPDATE rules SET enabled = ?2, body = ?3, updated_utc = ?4 WHERE id = ?1",
                    params![id, enabled, body, utc_now()],
                )?;
                if n == 0 {
                    return Err(StoreError::NotFound(format!("rule {id}")));
                }
                Ok(id)
            }
        }
    }

    pub fn delete_rule(&mut self, id: i64) -> Result<(), StoreError> {
        self.conn.execute("DELETE FROM rules WHERE id = ?1", [id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_round_trip() {
        let mut s = Store::open_in_memory().unwrap();
        let id = s.put_rule(None, true, r#"{"exe":"a.exe"}"#).unwrap();
        assert_eq!(s.rules().unwrap().len(), 1);
        s.put_rule(Some(id), false, r#"{"exe":"b.exe"}"#).unwrap();
        let r = s.rule(id).unwrap().unwrap();
        assert!(!r.enabled);
        assert_eq!(r.body, r#"{"exe":"b.exe"}"#);
        assert!(s.put_rule(Some(id + 1), true, "{}").is_err());
        s.delete_rule(id).unwrap();
        assert!(s.rule(id).unwrap().is_none());
    }
}
