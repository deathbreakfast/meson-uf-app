//! In-process Boson for the lab host, so "Build the zip" queues Meson's
//! `meson_zip_files` task and a worker here runs it.

use std::sync::Arc;

use boson_backend_mem::MemQueueBackend;
use boson_runtime::{configure as configure_boson, Boson};
use boson_valence_identity::{
    router_config_reject_external_system, ValenceExecutionContextFactory,
};
use valence::{ActorTrust, DatabaseRouter, RouterValenceFactory};

/// Start Boson on a mem queue with its worker in this process. Tasks run as the
/// actor that enqueued them.
pub fn wire_boson(router: Arc<DatabaseRouter>, default_key: &str) {
    // Force-link the Meson task into Boson's `auto_registry` inventory.
    let _ = std::any::type_name::<meson::jobs::MesonZipFilesParams>();
    let mut factory_cfg = router_config_reject_external_system(default_key);
    factory_cfg.actor_trust = ActorTrust::Internal;
    let valence_factory = RouterValenceFactory::arc(router, factory_cfg);
    let boson = Boson::builder()
        .queue_backend(Arc::new(MemQueueBackend::new()))
        .execution_context_factory(ValenceExecutionContextFactory::new(valence_factory))
        .auto_registry()
        .build()
        .expect("e2e Boson build");
    configure_boson(boson);
}
