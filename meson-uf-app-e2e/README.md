# meson-uf-app-e2e

Leptos host that mounts meson-app's My Files pages for Playwright. Lab-only:
insecure session cookies, `POST /api/test/seed-data`, harness auth (no lepton sign-in).

Every signed-in lab user holds `FilesRead`, the way a real host grants it to
its members group; the `no_files_read` seed user is the denied case.

## Run

```bash
export CARGO_BUILD_JOBS=1
cd meson-uf-app-e2e/end2end && npm ci && npx playwright install chromium && cd ../..
cargo leptos end-to-end --project meson-uf-app-e2e
```

Host listens on `127.0.0.1:3220`. Do not Ctrl-C; the run exits when Playwright finishes.

To drive it interactively instead (build the host, then step through scenarios
by hand in Playwright's UI mode):

```bash
cargo leptos serve --project meson-uf-app-e2e &
cd meson-uf-app-e2e/end2end && npx playwright test --ui
```

The lab host mounts the same page components as `MesonRoutes`, without `Lazy`
(wasm-split `Lazy` under `ParentRoute` panics on hydrate in the current Leptos
pin). Production hosts keep `MesonRoutes` for code-splitting.

Fixtures (two owner files, one peer file) are seeded once at process boot in
`e2e_valence.rs`, with real bytes (a PNG and a short text file) in a temp-dir
blob store, not through the upload flow — this host never mounts
`/api/files/upload`. The host serves `GET /api/files/{id}` (`file_route.rs`) for `MesonImg`: bytes
for an Available file the session user owns, 404 for a foreign or missing id,
401 when signed out. The preview scenarios run at 390px in dark mode. The
upload path is exercised by meson's own quarantine-pipeline
tests and by `unified-field-embedded/end2end`'s `meson-virus-scan.spec.ts`.

## Seed

`POST /api/test/seed-data` with JSON
`{ "auth": "owner" | "peer" | "unverified" | "anonymous" | "broken_session" }`.

Response includes the seeded fixture ids:
`{ "ok": true, "auth": "...", "fixtures": { "owner_image_file_id": "...", "owner_text_file_id": "...", "peer_file_id": "..." } }`.

The host also mounts Photon at `/ws/meson-files`, so open pages refresh live.
`POST /api/test/promote-file` with `{ "id": "..." }` finishes a scanning
file's virus scan as Clean and publishes `meson.file.updated`. Ask `seed-data`
for `"fresh": ["scanning"]` to get a row of your own to promote.

## Scenarios

- `pw-meson-my-files-populated-happy`
- `meson-preview-image-happy`
- `meson-preview-text-happy`
- `meson-preview-forbidden-sad`
- `pw-meson-file-page-scan-clean-live-happy`
- `pw-meson-unauth-gated-sad`
- `pw-meson-my-files-error-sad`
