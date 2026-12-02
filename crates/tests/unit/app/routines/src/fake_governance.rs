//! A Governance that answers like the routines API, for the sync tests.

use std::collections::BTreeMap;

use systemprompt_routines::model::{RoutineDefinition, RoutineId};
use systemprompt_routines::store::{
    ChangesPage, ConflictBody, PutRunBody, RemoteRow, SyncAnswer, SyncRequest,
};

/// A Governance that keeps rows in memory and answers like the routines API.
#[derive(Debug, Default)]
pub(crate) struct FakeGovernance {
    pub(crate) rows: BTreeMap<RoutineId, RemoteRow>,
    log: Vec<RoutineId>,
    pub(crate) down: bool,
    pub(crate) lose: bool,
    pub(crate) requests: Vec<String>,
    pub(crate) runs: Vec<PutRunBody>,
}

fn json(status: u16, body: &impl serde::Serialize) -> Option<SyncAnswer> {
    Some(SyncAnswer {
        status,
        body: serde_json::to_vec(body).ok()?,
    })
}

impl FakeGovernance {
    pub(crate) fn changes(&self, since: Option<&str>) -> ChangesPage {
        let from: usize = since.and_then(|cursor| cursor.parse().ok()).unwrap_or(0);
        let mut seen: Vec<&RoutineId> = Vec::new();
        for id in self.log.iter().skip(from).rev() {
            if !seen.contains(&id) {
                seen.push(id);
            }
        }
        let routines = seen
            .into_iter()
            .rev()
            .filter_map(|id| self.rows.get(id).cloned())
            .collect();
        ChangesPage {
            routines,
            cursor: self.log.len().to_string(),
            more: false,
        }
    }

    fn write(&mut self, row: &RemoteRow) -> Option<SyncAnswer> {
        self.log.push(row.id.clone());
        self.rows.insert(row.id.clone(), row.clone());
        if self.lose {
            self.lose = false;
            return None;
        }
        json(200, row)
    }

    pub(crate) fn handle(&mut self, request: &SyncRequest) -> Option<SyncAnswer> {
        if self.down {
            return None;
        }
        let revision = request
            .if_match()
            .unwrap_or_else(|| "-".to_owned())
            .replace('"', "");
        self.requests.push(format!(
            "{} {} {revision}",
            request.method(),
            request
                .path()
                .rsplit_once("/v1")
                .map_or("", |(_, tail)| tail)
        ));
        match request {
            SyncRequest::PutRoutine {
                routine,
                if_match,
                body,
            } => {
                let current = self.rows.get(routine).cloned();
                match (if_match, current) {
                    (None, Some(current)) => json(409, &ConflictBody { current }),
                    (Some(_), None) => Some(SyncAnswer {
                        status: 404,
                        body: Vec::new(),
                    }),
                    (Some(expected), Some(current))
                        if current.deleted || current.revision != *expected =>
                    {
                        json(409, &ConflictBody { current })
                    },
                    (_, current) => self.write(&RemoteRow {
                        id: routine.clone(),
                        revision: current.map_or(1, |row| row.revision + 1),
                        owner_device: Some(body.owner_device.to_string()),
                        owner_name: Some(body.owner_name.clone()),
                        definition: serde_json::to_value(&body.definition).ok(),
                        deleted: false,
                        updated_at: "2026-11-16T08:00:00Z".to_owned(),
                    }),
                }
            },
            SyncRequest::DeleteRoutine { routine, if_match } => {
                self.delete(routine, Some(*if_match))
            },
            SyncRequest::PutRun { body, .. } => {
                self.runs.push(body.clone());
                json(200, body)
            },
        }
    }

    pub(crate) fn delete(
        &mut self,
        routine: &RoutineId,
        expected: Option<i64>,
    ) -> Option<SyncAnswer> {
        let Some(current) = self.rows.get(routine).cloned() else {
            return Some(SyncAnswer {
                status: 404,
                body: Vec::new(),
            });
        };
        if current.deleted || expected.is_some_and(|revision| revision != current.revision) {
            return json(409, &ConflictBody { current });
        }
        let row = RemoteRow {
            revision: current.revision + 1,
            deleted: true,
            definition: Some(serde_json::json!({})),
            ..current
        };
        self.write(&row)
    }

    pub(crate) fn add_unclaimed(&mut self, id: &RoutineId, definition: &RoutineDefinition) {
        let row = RemoteRow {
            id: id.clone(),
            revision: 1,
            owner_device: Some(String::new()),
            owner_name: Some(String::new()),
            definition: serde_json::to_value(definition).ok(),
            deleted: false,
            updated_at: "2026-11-16T08:00:00Z".to_owned(),
        };
        self.log.push(id.clone());
        self.rows.insert(id.clone(), row);
    }
}
