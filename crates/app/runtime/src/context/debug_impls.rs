//! Hand-written `Debug` implementations for the application context planes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::{AppContext, ConfigPlane, DataPlane, Plugins, Subsystems};

impl std::fmt::Debug for AppContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppContext")
            .field("config", &"Config")
            .field("database", &"DbPool")
            .field("extension_registry", &self.plugins.extension_registry)
            .field("geoip_reader", &self.subsystems.geoip_reader.is_some())
            .field("content_config", &self.cfg.content_config.is_some())
            .field("route_classifier", &"RouteClassifier")
            .field("analytics_service", &"AnalyticsService")
            .field("fingerprint_repo", &self.data.fingerprint_repo.is_some())
            .field("user_service", &self.data.user_service.is_some())
            .field("app_paths", &"AppPaths")
            .field("marketplace_filter", &self.plugins.marketplace_filter)
            .field("event_bridge", &self.subsystems.event_bridge.status())
            .field("system_admin", &self.subsystems.system_admin.username())
            .field("mcp_registry", &"RegistryService")
            .field("authz_hook", &"SharedAuthzHook")
            .field("signing_keys", &self.subsystems.signing_keys)
            .field("governance", &self.subsystems.governance)
            .finish()
    }
}

impl std::fmt::Debug for DataPlane {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataPlane")
            .field("database", &"DbPool")
            .field("analytics_service", &"AnalyticsService")
            .field("fingerprint_repo", &self.fingerprint_repo.is_some())
            .field("user_service", &self.user_service.is_some())
            .field("a2a_repositories", &"A2ARepositories")
            .field("content_repositories", &"ContentRepositories")
            .field("oauth_repositories", &"OAuthRepositories")
            .field("user_repository", &"UserRepository")
            .field("service_repository", &"ServiceRepository")
            .field("coordination", &"CoordinationRepositories")
            .field("ai_repositories", &"AiRepositories")
            .field("analytics_repositories", &"AnalyticsRepositories")
            .field("file_repository", &"FileRepository")
            .field("mcp_session_repository", &"McpSessionRepository")
            .field("mcp_event_repository", &"McpEventRepository")
            .field("managed_repository", &"ManagedRepository")
            .finish()
    }
}

impl std::fmt::Debug for ConfigPlane {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigPlane")
            .field("boot", &self.boot)
            .field("config", &"Config")
            .field("app_paths", &"AppPaths")
            .field("files_config", &self.files_config)
            .field("content_config", &self.content_config.is_some())
            .field("route_classifier", &"RouteClassifier")
            .field("build", &self.build)
            .finish()
    }
}

impl std::fmt::Debug for Plugins {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plugins")
            .field("extension_registry", &self.extension_registry)
            .field("mcp_registry", &"RegistryService")
            .field("marketplace_filter", &self.marketplace_filter)
            .field("marketplace_cache", &self.marketplace_cache)
            .field("subject_providers", &self.subject_providers)
            .field("subjects", &self.subjects)
            .finish()
    }
}

impl std::fmt::Debug for Subsystems {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut debug = f.debug_struct("Subsystems");
        debug
            .field("system_admin", &self.system_admin.username())
            .field("logging", &self.logging)
            .field("authz_hook", &"SharedAuthzHook")
            .field("signing_keys", &self.signing_keys)
            .field("governance", &self.governance)
            .field("services", &self.services)
            .field("cache_epochs", &self.cache_epochs)
            .field("ai_service", &self.ai_service.is_some())
            .field("artifact_ingest", &self.artifact_ingest)
            .field(
                "schema_install_clean",
                &self.schema_install.boot().is_clean(),
            )
            .field("event_bridge", &self.event_bridge.status())
            .field("event_router", &self.event_router)
            .field("geoip_reader", &self.geoip_reader.is_some())
            .field("file_storage", &"FileStorage")
            .field("shutdown", &"ShutdownRequest")
            .field(
                "background_tasks_in_flight",
                &self.background_tasks.in_flight(),
            )
            .field("spawner", &"Spawner")
            .field("publish_guard", &"Mutex<PublishGuard>")
            .field("connector_tokens", &"TokenCache")
            .field("documents", &self.documents);
        #[cfg(feature = "notifications")]
        debug.field("notifications", &self.notifications);
        #[cfg(feature = "brain")]
        debug.field("brain", &self.brain);
        debug.finish()
    }
}
