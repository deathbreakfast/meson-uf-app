//! Permission manifest for the Meson My Files app.

use uf_product_macros::UfPermissionManifest;

/// Meson app permission domain for the platform catalog.
///
/// My Files needs no permission: every signed-in user can list, preview,
/// download and delete their own uploads. The session's Valence handle and the
/// File tables' own policies keep each user to their own files, so a product
/// that wants a Gauge permission on its uploads puts it in its own Valence
/// schema, not here. [`MesonPermission::StorageAdmin`] covers the cross-user
/// Storage views.
#[allow(clippy::expl_impl_clone_on_copy)]
#[derive(UfPermissionManifest)]
#[permission_manifest(
    domain_key = "meson",
    domain_name = "Meson",
    domain_description = "My Files browser across File-trait uploads"
)]
pub enum MesonPermission {
    /// Site owners: storage use and estimated cost for everyone, and the cost settings.
    #[permission(
        description = "See how much storage everyone on the site uses and what it costs, and change the cost settings"
    )]
    StorageAdmin,
}
