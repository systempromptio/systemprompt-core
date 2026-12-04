//! Schedules: create, list, read, edit, delete, pause, resume and fire now. A
//! fired schedule starts a `Remote` session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_identifiers::ScheduledJobId;
use systemprompt_models::ApiPaths;
use systemprompt_models::sessions::{
    CreateScheduleRequest, ScheduleDetail, SchedulePage, ScheduleSummary, SetSchedulePausedRequest,
    StartRemoteSessionResponse, UpdateScheduleRequest,
};

use crate::phone::{PhoneClient, PhoneResult};

const SCHEDULE_ID: &str = "schedule_id";

impl PhoneClient {
    pub async fn create_schedule(
        &self,
        request: &CreateScheduleRequest,
    ) -> PhoneResult<ScheduleSummary> {
        let url = self.url(ApiPaths::SESSION_SCHEDULES, &[])?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

    pub async fn list_schedules(&self) -> PhoneResult<SchedulePage> {
        let url = self.url(ApiPaths::SESSION_SCHEDULES, &[])?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn read_schedule(&self, id: &ScheduledJobId) -> PhoneResult<ScheduleDetail> {
        let url = self.url(
            ApiPaths::SESSION_SCHEDULE_ROUTE,
            &[(SCHEDULE_ID, id.as_str())],
        )?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn update_schedule(
        &self,
        id: &ScheduledJobId,
        request: &UpdateScheduleRequest,
    ) -> PhoneResult<ScheduleSummary> {
        let url = self.url(
            ApiPaths::SESSION_SCHEDULE_ROUTE,
            &[(SCHEDULE_ID, id.as_str())],
        )?;
        self.call(self.request(Method::PUT, url).json(request))
            .await
    }

    pub async fn delete_schedule(&self, id: &ScheduledJobId) -> PhoneResult<()> {
        let url = self.url(
            ApiPaths::SESSION_SCHEDULE_ROUTE,
            &[(SCHEDULE_ID, id.as_str())],
        )?;
        self.call_empty(self.request(Method::DELETE, url)).await
    }

    pub async fn pause_schedule(&self, id: &ScheduledJobId) -> PhoneResult<ScheduleSummary> {
        self.set_schedule_paused(id, true).await
    }

    pub async fn resume_schedule(&self, id: &ScheduledJobId) -> PhoneResult<ScheduleSummary> {
        self.set_schedule_paused(id, false).await
    }

    pub async fn run_schedule_now(
        &self,
        id: &ScheduledJobId,
    ) -> PhoneResult<StartRemoteSessionResponse> {
        let url = self.url(
            ApiPaths::SESSION_SCHEDULE_RUN_ROUTE,
            &[(SCHEDULE_ID, id.as_str())],
        )?;
        self.call(self.request(Method::POST, url)).await
    }

    async fn set_schedule_paused(
        &self,
        id: &ScheduledJobId,
        paused: bool,
    ) -> PhoneResult<ScheduleSummary> {
        let url = self.url(
            ApiPaths::SESSION_SCHEDULE_PAUSE_ROUTE,
            &[(SCHEDULE_ID, id.as_str())],
        )?;
        self.call(
            self.request(Method::PUT, url)
                .json(&SetSchedulePausedRequest { paused }),
        )
        .await
    }
}
