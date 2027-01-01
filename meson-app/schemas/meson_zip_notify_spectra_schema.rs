use spectra::spectra_schema;

spectra_schema! {
    MesonZipNotify {
        store: "default",
        table: "meson_zip_notify",
        version: "0.1.0",
        description: "What the meson.zip.ready subscriber did with each event: notified, already notified, or failed at a stage (Photon retries failures)",
        fields: [
            task_id: {
                r#type: String,
                classification: { pii: false, safe_for_console: true },
            },
            outcome: {
                r#type: String,
                classification: { pii: false, safe_for_console: true },
            },
            stage: {
                r#type: String,
                classification: { pii: false, safe_for_console: true },
            },
            error: {
                r#type: String,
                classification: { pii: false, safe_for_console: false },
            },
        ],
    }
}
