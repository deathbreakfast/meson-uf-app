//! Harness auth: tower-sessions e2e keys → `AuthContext` (no lepton Backend).

use leptos::prelude::*;
use uf_product::models::auth::{AnonymousUser, AuthSession, AuthenticatedUser};
use uf_product::{provide_auth_context, provide_auth_dialog_controller};

#[cfg(feature = "ssr")]
const E2E_AUTH_KEY: &str = "e2e_auth_kind";

/// Higgs / Valence session user ids (`table:id`).
#[cfg(feature = "ssr")]
pub const E2E_OWNER_USER: &str = "user:owner";
#[cfg(feature = "ssr")]
pub const E2E_PEER_USER: &str = "user:peer";
#[cfg(feature = "ssr")]
pub const E2E_UNVERIFIED_USER: &str = "user:unverified";
/// Holds `StorageAdmin`.
#[cfg(feature = "ssr")]
pub const E2E_SITE_OWNER_USER: &str = "user:siteowner";
/// Owns the 2,600 files the My Files list specs page through.
#[cfg(feature = "ssr")]
pub const E2E_BULK_USER: &str = "user:bulk";
/// Has no files at all.
#[cfg(feature = "ssr")]
pub const E2E_EMPTY_USER: &str = "user:empty";
/// Not a `table:id` shape — `RecordId::parse` rejects it, so any handler
/// calling `session_user_record_id` fails with a real `auth:` error.
#[cfg(feature = "ssr")]
pub const E2E_BROKEN_SESSION_USER: &str = "not-a-valid-record-id";

/// Session kinds for Playwright seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum E2eAuthKind {
    /// Signed out.
    Anonymous,
    /// Owns the seeded fixture files.
    Owner,
    /// A second user — used for the foreign-id / IDOR sad path.
    Peer,
    /// Authenticated but email unverified.
    Unverified,
    /// Authenticated with a session user id that isn't a valid Valence
    /// `RecordId` — drives the My Files list/preview `io`/`auth` error path.
    BrokenSession,
    /// A site owner: holds `StorageAdmin` (Everyone tab, cost settings).
    SiteOwner,
    /// Owns 2,600 files (seeded with `bulk: true`).
    Bulk,
    /// Signed in with no files.
    Empty,
}

impl E2eAuthKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Anonymous => "anonymous",
            Self::Owner => "owner",
            Self::Peer => "peer",
            Self::Unverified => "unverified",
            Self::BrokenSession => "broken_session",
            Self::SiteOwner => "site_owner",
            Self::Bulk => "bulk",
            Self::Empty => "empty",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw {
            "owner" | "authenticated_verified" => Self::Owner,
            "peer" => Self::Peer,
            "unverified" | "authenticated_unverified" => Self::Unverified,
            "broken_session" => Self::BrokenSession,
            "site_owner" => Self::SiteOwner,
            "bulk" => Self::Bulk,
            "empty" => Self::Empty,
            _ => Self::Anonymous,
        }
    }

    #[cfg(feature = "ssr")]
    pub const fn session_user_id(self) -> Option<&'static str> {
        match self {
            Self::Anonymous => None,
            Self::Owner => Some(E2E_OWNER_USER),
            Self::Peer => Some(E2E_PEER_USER),
            Self::Unverified => Some(E2E_UNVERIFIED_USER),
            Self::BrokenSession => Some(E2E_BROKEN_SESSION_USER),
            Self::SiteOwner => Some(E2E_SITE_OWNER_USER),
            Self::Bulk => Some(E2E_BULK_USER),
            Self::Empty => Some(E2E_EMPTY_USER),
        }
    }

    pub fn to_session(self) -> AuthSession {
        match self {
            Self::Anonymous => AuthSession::Anonymous(AnonymousUser { reason: None }),
            Self::Owner => AuthSession::Authenticated(AuthenticatedUser {
                user_id: "owner".into(),
                email: Some("owner@example.com".into()),
                display_name: Some("Owner".into()),
                avatar_url: None,
                roles: vec!["user".into()],
                email_verified: true,
            }),
            Self::Peer => AuthSession::Authenticated(AuthenticatedUser {
                user_id: "peer".into(),
                email: Some("peer@example.com".into()),
                display_name: Some("Peer".into()),
                avatar_url: None,
                roles: vec!["user".into()],
                email_verified: true,
            }),
            Self::Unverified => AuthSession::Authenticated(AuthenticatedUser {
                user_id: "unverified".into(),
                email: Some("unverified@example.com".into()),
                display_name: Some("Unverified".into()),
                avatar_url: None,
                roles: vec!["user".into()],
                email_verified: false,
            }),
            Self::SiteOwner => AuthSession::Authenticated(AuthenticatedUser {
                user_id: "siteowner".into(),
                email: Some("siteowner@example.com".into()),
                display_name: Some("Site Owner".into()),
                avatar_url: None,
                roles: vec!["user".into()],
                email_verified: true,
            }),
            Self::Bulk => AuthSession::Authenticated(AuthenticatedUser {
                user_id: "bulk".into(),
                email: Some("bulk@example.com".into()),
                display_name: Some("Bulk".into()),
                avatar_url: None,
                roles: vec!["user".into()],
                email_verified: true,
            }),
            Self::Empty => AuthSession::Authenticated(AuthenticatedUser {
                user_id: "empty".into(),
                email: Some("empty@example.com".into()),
                display_name: Some("Empty".into()),
                avatar_url: None,
                roles: vec!["user".into()],
                email_verified: true,
            }),
            Self::BrokenSession => AuthSession::Authenticated(AuthenticatedUser {
                user_id: "broken".into(),
                email: Some("broken@example.com".into()),
                display_name: Some("Broken Session".into()),
                avatar_url: None,
                roles: vec!["user".into()],
                email_verified: true,
            }),
        }
    }
}

#[server(E2eGetAuthKind)]
pub async fn e2e_get_auth_kind() -> Result<String, ServerFnError> {
    #[cfg(feature = "ssr")]
    {
        use leptos_axum::extract;
        use tower_sessions::Session;

        let session: Session = extract().await?;
        let kind = session
            .get::<String>(E2E_AUTH_KEY)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?
            .unwrap_or_else(|| E2eAuthKind::Anonymous.as_str().to_string());
        Ok(kind)
    }
    #[cfg(not(feature = "ssr"))]
    {
        Ok(E2eAuthKind::Anonymous.as_str().to_string())
    }
}

/// Resolve e2e session → AuthContext under Suspense.
#[component]
pub fn E2eAuthProvider(children: ChildrenFn) -> impl IntoView {
    let auth_kind = Resource::new(
        || (),
        |()| async move {
            e2e_get_auth_kind()
                .await
                .unwrap_or_else(|_| E2eAuthKind::Anonymous.as_str().to_string())
        },
    );

    view! {
        <Suspense fallback=|| {
            view! { <div data-testid="e2e-auth-loading" style="display:none" /> }
        }>
            {move || {
                let kind = auth_kind
                    .get()
                    .map_or(E2eAuthKind::Anonymous, |raw| E2eAuthKind::parse(&raw));
                let _auth = provide_auth_context(kind.to_session());
                let _auth_dialog = provide_auth_dialog_controller();
                view! {
                    <div
                        data-testid="e2e-auth-bootstrap"
                        data-auth=kind.as_str()
                        style="display:none"
                    />
                    {children()}
                }
            }}
        </Suspense>
    }
}

#[cfg(feature = "ssr")]
pub async fn write_e2e_auth_kind(
    session: &tower_sessions::Session,
    kind: E2eAuthKind,
) -> anyhow::Result<()> {
    session
        .insert(E2E_AUTH_KEY, kind.as_str().to_string())
        .await
        .map_err(|e| anyhow::anyhow!(e.to_string()))
}

/// Mirror e2e tower-session into `higgs_identity::SessionSnapshot`.
#[cfg(feature = "ssr")]
pub async fn inject_e2e_session_snapshot(
    session: tower_sessions::Session,
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use higgs_identity::SessionSnapshot;

    let kind = session
        .get::<String>(E2E_AUTH_KEY)
        .await
        .ok()
        .flatten()
        .map_or(E2eAuthKind::Anonymous, |raw| E2eAuthKind::parse(&raw));
    if let Some(user_id) = kind.session_user_id() {
        req.extensions_mut()
            .insert(SessionSnapshot::new(user_id, b"e2e-auth-hash"));
    }
    next.run(req).await
}

/// Session user id for the e2e auth kind stored in `session`, if signed in.
#[cfg(feature = "ssr")]
pub async fn e2e_session_user_id(session: &tower_sessions::Session) -> Option<&'static str> {
    session
        .get::<String>(E2E_AUTH_KEY)
        .await
        .ok()
        .flatten()
        .and_then(|raw| E2eAuthKind::parse(&raw).session_user_id())
}

/// Lab stand-in for a Gauge-backed host: only `site_owner` holds
/// `StorageAdmin`. My Files itself needs no permission.
#[cfg(feature = "ssr")]
pub struct E2ePermissionBackend;

#[cfg(feature = "ssr")]
#[async_trait::async_trait]
impl uf_product::permissions::PermissionBackend for E2ePermissionBackend {
    async fn has_permission(&self, permission_name: &str) -> Result<bool, ServerFnError> {
        let session: tower_sessions::Session = leptos_axum::extract().await?;
        let kind = session
            .get::<String>(E2E_AUTH_KEY)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?
            .map_or(E2eAuthKind::Anonymous, |raw| E2eAuthKind::parse(&raw));
        let allowed = match kind {
            E2eAuthKind::SiteOwner => permission_name == "StorageAdmin",
            _ => false,
        };
        Ok(allowed)
    }
}
