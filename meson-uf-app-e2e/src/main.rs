//! Axum + Leptos host for meson-app `MesonRoutes` Playwright.

#![allow(clippy::print_stdout, missing_docs)]
// Boot-time setup: panicking here (logger, executor, leptos config) is the
// correct behavior for a lab host — there is no caller to recover into.
#![allow(clippy::expect_used)]

use axum::extract::Extension;
use axum::middleware::from_fn;
use axum::routing::{get, post};
use axum::Router;
use leptos::config::get_configuration;
use leptos::prelude::provide_context;
use leptos_axum::{generate_route_list, LeptosRoutes};
use meson_uf_app_e2e::seed::seed_data;
use meson_uf_app_e2e::{
    build_photon, e2e_higgs_config, e2e_router, init_e2e_valence, inject_e2e_session_snapshot,
    shell, App, AppState, E2ePhotonAuth,
};
use photon_axum::ws_router;
use tower_http::services::ServeDir;
use tower_sessions::{MemoryStore, SessionManagerLayer};

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    simple_logger::init_with_level(log::Level::Info).expect("logger");
    any_spawner::Executor::init_tokio().expect("tokio executor");

    tokio::task::LocalSet::new().run_until(serve()).await
}

async fn serve() -> anyhow::Result<()> {
    init_e2e_valence().await;
    let photon = build_photon()?;
    meson_uf_app_e2e::seed::init_e2e_storage().await;

    let conf = get_configuration(None).expect("leptos config");
    let leptos_options = conf.leptos_options;
    let addr = leptos_options.site_addr;
    let routes = generate_route_list(App);

    let site_root = std::path::PathBuf::from(leptos_options.site_root.as_ref());
    let pkg_dir = site_root.join(leptos_options.site_pkg_dir.as_ref());
    let fonts_dir = site_root.join("fonts");

    let session_store = MemoryStore::default();
    let session_layer = SessionManagerLayer::new(session_store)
        .with_secure(false)
        .with_same_site(tower_sessions::cookie::SameSite::Lax)
        .with_name("uf_meson_uf_app_e2e")
        .with_path("/");

    let higgs_config = e2e_higgs_config();
    let leptos_options_for_routes = leptos_options.clone();
    let route_context = {
        let higgs = higgs_config.clone();
        move || {
            provide_context::<std::sync::Arc<higgs::HiggsConfig>>(higgs.clone());
            uf_product::permissions::provide_permission_backend(std::sync::Arc::new(
                meson_uf_app_e2e::E2ePermissionBackend,
            ));
        }
    };
    let app_state = AppState {
        leptos_options: leptos_options.clone(),
        photon,
    };
    let db_router = e2e_router();

    let app = Router::new()
        .route("/health", get(|| async { axum::http::StatusCode::OK }))
        .route("/api/test/seed-data", post(seed_data))
        .route(
            "/api/test/promote-file",
            post(meson_uf_app_e2e::promote_route::promote_file),
        )
        .route(
            "/api/files/{id}",
            get(meson_uf_app_e2e::file_route::get_file),
        )
        .route(
            "/api/test/notifications",
            get(meson_uf_app_e2e::notifications_route::list_notifications),
        )
        .merge(meson_app::zips::meson_zip_routes())
        .nest_service("/pkg", ServeDir::new(pkg_dir))
        .nest_service("/fonts", ServeDir::new(fonts_dir))
        .leptos_routes_with_context(&app_state, routes, route_context.clone(), move || {
            shell(leptos_options_for_routes.clone())
        })
        .fallback(leptos_axum::file_and_error_handler_with_context::<
            AppState,
            _,
        >(route_context, shell));

    let app = ws_router::<AppState, E2ePhotonAuth>(app)
        .layer(from_fn(inject_e2e_session_snapshot))
        .layer(Extension(db_router))
        .layer(Extension(higgs_config))
        .layer(session_layer)
        .with_state(app_state);

    log::info!("meson-uf-app-e2e listening on http://{addr} (Photon /ws/meson-files mounted)");
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app.into_make_service()).await?;
    Ok(())
}
