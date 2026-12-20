//! Set Mix transitions in the library. The body is the engine's JSON; the
//! library only keeps it, keyed by (set, from track, to track).

use rusqlite::{OptionalExtension, params};

use crate::{Library, Result};

impl Library {
    /// Store a track's energy computed from its waveform (1..=10; below 0 =
    /// it cannot be computed, do not try again until the next analysis).
    pub fn set_energy_calc(&self, id: i64, energy: f64) -> Result<()> {
        self.conn.execute("UPDATE tracks SET energy_calc = ?1 WHERE id = ?2", params![energy, id])?;
        Ok(())
    }

    /// Tracks with an analysis but no computed energy yet.
    pub fn tracks_missing_energy_calc(&self) -> Result<Vec<i64>> {
        let mut st = self.conn.prepare("SELECT id FROM tracks WHERE energy_calc = 0 AND anlz != '' ORDER BY id")?;
        let ids = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(ids)
    }

    /// The stored transition between two tracks of a set: (JSON body, edited).
    pub fn set_transition(&self, set_id: i64, from: i64, to: i64) -> Result<Option<(String, bool)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT body, edited FROM set_transitions WHERE set_id = ?1 AND from_track = ?2 AND to_track = ?3",
                params![set_id, from, to],
                |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)),
            )
            .optional()?)
    }

    pub fn save_set_transition(&self, set_id: i64, from: i64, to: i64, body: &str, edited: bool) -> Result<()> {
        self.conn.execute(
            "INSERT INTO set_transitions(set_id, from_track, to_track, body, edited) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(set_id, from_track, to_track) DO UPDATE SET body = excluded.body, edited = excluded.edited",
            params![set_id, from, to, body, edited],
        )?;
        self.conn.execute(
            "INSERT INTO set_mix(set_id, updated) VALUES (?1, datetime('now'))
             ON CONFLICT(set_id) DO UPDATE SET updated = excluded.updated",
            [set_id],
        )?;
        Ok(())
    }

    /// Drop the transitions of pairs no longer next to each other, except
    /// hand-edited ones (they come back if the pair does). Returns how many went.
    pub fn prune_set_transitions(&self, set_id: i64, keep_pairs: &[(i64, i64)]) -> Result<usize> {
        let stored: Vec<(i64, i64)> = {
            let mut st = self
                .conn
                .prepare("SELECT from_track, to_track FROM set_transitions WHERE set_id = ?1 AND edited = 0")?;
            st.query_map([set_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
        };
        let mut gone = 0;
        for (from, to) in stored.into_iter().filter(|p| !keep_pairs.contains(p)) {
            gone += self.conn.execute(
                "DELETE FROM set_transitions WHERE set_id = ?1 AND from_track = ?2 AND to_track = ?3",
                params![set_id, from, to],
            )?;
        }
        Ok(gone)
    }
}

#[cfg(test)]
mod tests {
    use crate::Library;

    fn lib_with_set() -> (Library, i64) {
        let mut lib = Library::in_memory().unwrap();
        for i in 1..=3 {
            lib.conn()
                .execute("INSERT INTO tracks(path, title) VALUES (?1, ?2)", rusqlite::params![format!("/m/{i}.mp3"), format!("T{i}")])
                .unwrap();
        }
        let set = lib.create_playlist(0, "Sobota", false, true).unwrap();
        (lib, set)
    }

    #[test]
    fn computed_energy_is_stored() {
        let (mut lib, _) = lib_with_set();
        lib.conn.execute("UPDATE tracks SET anlz = '/a.DAT' WHERE id IN (1, 2)", []).unwrap();
        assert_eq!(lib.tracks_missing_energy_calc().unwrap(), vec![1, 2]);
        lib.set_energy_calc(1, 6.5).unwrap();
        lib.set_energy_calc(2, -1.0).unwrap();
        assert_eq!(lib.tracks_missing_energy_calc().unwrap(), Vec::<i64>::new());
        assert_eq!(lib.track(1).unwrap().unwrap().energy_calc, 6.5);
        // A new analysis means a new waveform: compute again.
        lib.set_analysis(1, "/b.DAT", None, None, 0.0).unwrap();
        assert_eq!(lib.tracks_missing_energy_calc().unwrap(), vec![1]);
    }

    #[test]
    fn saves_and_loads() {
        let (lib, set) = lib_with_set();
        assert_eq!(lib.set_transition(set, 1, 2).unwrap(), None);
        lib.save_set_transition(set, 1, 2, "{\"a\":1}", false).unwrap();
        lib.save_set_transition(set, 1, 2, "{\"a\":2}", true).unwrap();
        assert_eq!(lib.set_transition(set, 1, 2).unwrap(), Some(("{\"a\":2}".into(), true)));
    }

    #[test]
    fn prune_keeps_edited_pairs() {
        let (lib, set) = lib_with_set();
        lib.save_set_transition(set, 1, 2, "{}", true).unwrap();
        lib.save_set_transition(set, 2, 3, "{}", false).unwrap();
        lib.save_set_transition(set, 3, 1, "{}", false).unwrap();
        // Now the order is 3 → 1 only.
        assert_eq!(lib.prune_set_transitions(set, &[(3, 1)]).unwrap(), 1);
        assert!(lib.set_transition(set, 1, 2).unwrap().is_some());
        assert!(lib.set_transition(set, 2, 3).unwrap().is_none());
        assert!(lib.set_transition(set, 3, 1).unwrap().is_some());
    }

    #[test]
    fn deleting_the_set_deletes_its_transitions() {
        let (mut lib, set) = lib_with_set();
        lib.save_set_transition(set, 1, 2, "{}", true).unwrap();
        lib.delete_playlist(set).unwrap();
        let n: i64 = lib.conn().query_row("SELECT count(*) FROM set_transitions", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }
}
