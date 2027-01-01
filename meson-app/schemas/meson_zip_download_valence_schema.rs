use valence::prelude::*;

/// One background zip Meson built for someone: whose it is and when its link stops working.
valence_schema! {
    MesonZipDownload {
        repository: "https://github.com/unified-field-dev/meson-uf-app",
        table: "meson_zip_download",
        version: "0.1.0",
        database: crate::storage::DEFAULT_STORAGE,
        description: "A background zip of My Files, keyed by Meson's Boson task id: its owner, file counts and link expiry. Writer: the meson.zip.ready subscriber (meson_app::zips), as the owner. Reader: GET /meson/zips/{task_id}.",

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
            expires_at: { r#type: FieldType::DateTime, required: true },
            created_at: { r#type: FieldType::DateTime, required: true },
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
