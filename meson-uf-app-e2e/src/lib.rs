//! Meson `MesonRoutes` Playwright host.
#![allow(missing_docs)]
// Lab-only harness: boot/seed failures should panic immediately rather than
// propagate `Result`s through test setup that has no caller to recover.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod app;
#[cfg(feature = "ssr")]
mod app_state;
#[cfg(feature = "ssr")]
mod boson_boot;
#[cfg(feature = "ssr")]
mod e2e_valence;
#[cfg(feature = "ssr")]
pub mod file_route;
mod gate_demos;
mod harness_auth_menu;
mod meson_routes_eager;
#[cfg(feature = "ssr")]
pub mod notifications_route;
#[cfg(feature = "ssr")]
mod photon_auth;
#[cfg(feature = "ssr")]
mod photon_boot;
#[cfg(feature = "ssr")]
pub mod promote_route;
#[cfg(feature = "ssr")]
pub mod seed;

pub use app::{shell, App};
#[cfg(feature = "ssr")]
pub use app_state::AppState;
#[cfg(feature = "ssr")]
pub use e2e_valence::{e2e_higgs_config, e2e_router, init_e2e_valence};
#[cfg(feature = "ssr")]
pub use gate_demos::{inject_e2e_session_snapshot, E2ePermissionBackend};
#[cfg(feature = "ssr")]
pub use photon_auth::E2ePhotonAuth;
#[cfg(feature = "ssr")]
pub use photon_boot::build_photon;
