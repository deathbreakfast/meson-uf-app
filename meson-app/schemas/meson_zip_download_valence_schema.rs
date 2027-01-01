use valence::prelude::*;

/// One background zip someone asked for: whose it is, and once built, when its link stops working.
valence_schema! {
    MesonZipDownload {
        repository: "https://github.com/unified-field-dev/meson-uf-app",
        table: "meson_zip_download",
        version: "0.1.0",
        database: crate::storage::DEFAULT_STORAGE,
        description: "A background zip of My Files, keyed by Meson's Boson task id: its owner, file counts, link expiry and when the owner was told. Writers: download_my_files creates it when the zip is queued; the meson.zip.ready subscriber (meson_app::zips) fills in the expiry and notified_at. Both run as the owner. Reader: GET /meson/zips/{task_id}.",

        policies: {
            read:   { allow: [ZIP_OWNER] },
            create: { allow: [ZIP_OWNER] },
            update: { allow: [ZIP_OWNER] },
            delete: { allow: [ZIP_OWNER] },
        },

        fields: [
            id: { r#type: FieldType::String, primary_key: true, required: true },
            owner: { r#type: FieldType::Record("user"), required: true },
            files_included: { r#type: FieldType::Integer, required: true },
            files_skipped: { r#type: FieldType::Integer, required: true },
            created_at: { r#type: FieldType::DateTime, required: true },
            // Unset until the zip is stored; the link works until then plus 24 hours.
            expires_at: { r#type: FieldType::DateTime, required: false },
            // When the owner's notification went out; set once, so a retried event doesn't send twice.
            notified_at: { r#type: FieldType::DateTime, required: false },
        ],

        connections: [
            owner: {
                table: "user",
                cardinality: HasOne,
                required: true,
                on_delete: Cascade,
                // Codegen stub for the `user` hop, as in Meson's File trait; ids stay `user:<id>`.
                model: "meson::generated::E2eMesonSoftUser",
            },
        ],
    }
}
