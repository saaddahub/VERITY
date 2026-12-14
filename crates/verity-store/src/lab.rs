//! Stored Lab experiments and their runs (docs/08-lab.md, "State machine").
//! The store keeps the JSON; `verity-lab` and the service give it meaning.

use rusqlite::{params, OptionalExtension, Row};

use crate::{utc_now, Store, StoreError};

#[derive(Debug, Clone, PartialEq)]
pub struct ExperimentRow {
    pub id: i64,
    pub game_id: i64,
    /// The change in words: the action's title or the user's own name for it.
    pub name: String,
    /// A catalog action id, or "manual" for a change the user makes.
    pub action_id: String,
    pub params_json: String,
    pub protocol_json: String,
    pub seed: u64,
    /// created, running, done or aborted.
    pub status: String,
    pub result_json: Option<String>,
    pub created_utc: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunRow {
    pub block: i64,
    pub arm: String,
    pub order_idx: i64,
    pub session_id: Option<i64>,
    pub valid: bool,
    pub invalid_reason: Option<String>,
    pub metrics_json: Option<String>,
}

const EXPERIMENT_COLS: &str = "id, game_id, name, action_id, params_json, protocol_json, seed,
     status, result_json, created_utc";

fn experiment(r: &Row) -> rusqlite::Result<ExperimentRow> {
    Ok(ExperimentRow {
        id: r.get(0)?,
        game_id: r.get(1)?,
        name: r.get(2)?,
        action_id: r.get(3)?,
        params_json: r.get(4)?,
        protocol_json: r.get(5)?,
        // SQLite integers are signed; the seed round-trips through the cast.
        seed: r.get::<_, i64>(6)? as u64,
        status: r.get(7)?,
        result_json: r.get(8)?,
        created_utc: r.get(9)?,
    })
}

impl Store {
    pub fn insert_experiment(
        &mut self,
        game_id: i64,
        name: &str,
        action_id: &str,
        params_json: &str,
        protocol_json: &str,
        seed: u64,
    ) -> Result<i64, StoreError> {
        self.conn.execute(
            "INSERT INTO experiments (game_id, name, action_id, params_json, protocol_json,
                 seed, status, created_utc)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'created', ?7)",
            params![
                game_id,
                name,
                action_id,
                params_json,
                protocol_json,
                seed as i64,
                utc_now()
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// All experiments, newest first.
    pub fn experiments(&self) -> Result<Vec<ExperimentRow>, StoreError> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {EXPERIMENT_COLS} FROM experiments ORDER BY id DESC"
        ))?;
        let rows = st.query_map([], experiment)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn experiment(&self, id: i64) -> Result<Option<ExperimentRow>, StoreError> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {EXPERIMENT_COLS} FROM experiments WHERE id = ?1"),
                [id],
                experiment,
            )
            .optional()?)
    }

    pub fn set_experiment_status(
        &mut self,
        id: i64,
        status: &str,
        result_json: Option<&str>,
    ) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE experiments SET status = ?2, result_json = COALESCE(?3, result_json)
             WHERE id = ?1",
            params![id, status, result_json],
        )?;
        Ok(())
    }

    pub fn insert_run(&mut self, experiment_id: i64, r: &RunRow) -> Result<i64, StoreError> {
        self.conn.execute(
            "INSERT INTO runs (experiment_id, block, arm, order_idx, session_id, valid,
                 invalid_reason, metrics_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                experiment_id,
                r.block,
                r.arm,
                r.order_idx,
                r.session_id,
                r.valid,
                r.invalid_reason,
                r.metrics_json
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// An experiment's runs in the order they happened.
    pub fn runs(&self, experiment_id: i64) -> Result<Vec<RunRow>, StoreError> {
        let mut st = self.conn.prepare(
            "SELECT block, arm, order_idx, session_id, valid, invalid_reason, metrics_json
             FROM runs WHERE experiment_id = ?1 ORDER BY id",
        )?;
        let rows = st.query_map([experiment_id], |r| {
            Ok(RunRow {
                block: r.get(0)?,
                arm: r.get(1)?,
                order_idx: r.get(2)?,
                session_id: r.get(3)?,
                valid: r.get::<_, Option<i64>>(4)?.unwrap_or(0) != 0,
                invalid_reason: r.get(5)?,
                metrics_json: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use crate::{NewGame, Store};

    use super::RunRow;

    #[test]
    fn experiments_and_runs_round_trip() {
        let mut s = Store::open_in_memory().unwrap();
        s.sync_games(
            &["steam"],
            &[NewGame {
                name: "Game",
                exe_path: r"C:\g\game.exe",
                source: "steam",
                launcher_id: Some("1"),
            }],
            &|_| false,
        )
        .unwrap();
        let gid = s.games().unwrap()[0].id;
        let id = s
            .insert_experiment(
                gid,
                "Power mode",
                "power.session_overlay",
                "{}",
                "{}",
                u64::MAX,
            )
            .unwrap();
        let e = s.experiment(id).unwrap().unwrap();
        assert_eq!((e.seed, e.status.as_str()), (u64::MAX, "created"));
        let run = RunRow {
            block: 0,
            arm: "B".into(),
            order_idx: 0,
            session_id: None,
            valid: false,
            invalid_reason: Some("the charger was pulled out".into()),
            metrics_json: None,
        };
        s.insert_run(id, &run).unwrap();
        assert_eq!(s.runs(id).unwrap(), vec![run]);
        s.set_experiment_status(id, "done", Some("{\"x\":1}"))
            .unwrap();
        s.set_experiment_status(id, "done", None).unwrap();
        let e = s.experiment(id).unwrap().unwrap();
        assert_eq!(e.result_json.as_deref(), Some("{\"x\":1}"));
        assert_eq!(s.experiments().unwrap().len(), 1);
    }
}
