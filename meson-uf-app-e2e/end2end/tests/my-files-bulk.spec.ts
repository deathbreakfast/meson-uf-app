import { expect, seedAuth, test, waitForHydrated } from "./fixtures";
import type { Page } from "@playwright/test";

// The `bulk` user's rows (see `seed_bulk_files` in e2e_valence.rs): row `i` is
// `bulk-<i>` in `e2e_meson_file` when even and `e2e_meson_owned_file` when odd,
// uploaded `i` hours after 2026-01-01, so newest first page 1 holds 2599–2550
// and page 2 holds 2549–2500. Row 2500 is quarantined.
//
// The lab lowers the background-zip threshold to 20 files
// (`MESON_APP_ZIP_BACKGROUND_FILES` in lanes.conf).

function bulkId(i: number): string {
  const table = i % 2 === 0 ? "e2e_meson_file" : "e2e_meson_owned_file";
  return `${table}:bulk-${String(i).padStart(4, "0")}`;
}

function row(page: Page, id: string) {
  return page.getByTestId(`data-table-row-${id}`);
}

async function check(page: Page, id: string, modifiers: ("Shift")[] = []) {
  await row(page, id).locator("input[type=checkbox]").click({ force: true, modifiers });
}

async function openList(page: Page, query = "") {
  await page.goto(`/meson${query}`);
  await waitForHydrated(page);
  await expect(page.getByTestId("meson-files-table")).toHaveAttribute("data-loading", "false");
}

type LabNotification = { kind: string; title: string; message: string; url: string | null };

/** The session user's notifications, newest first (lab-only probe). */
async function notifications(page: Page): Promise<LabNotification[]> {
  const res = await page.request.get("/api/test/notifications");
  expect(res.ok()).toBeTruthy();
  return res.json() as Promise<LabNotification[]>;
}

/** As `bulk`, build a 21-file zip in the background and return its notification. */
async function buildBackgroundZip(page: Page): Promise<LabNotification> {
  await seedAuth(page, "bulk");
  const before = (await notifications(page)).length;
  await openList(page);
  const boxes = page.getByTestId("meson-files-table").locator("tbody input[type=checkbox]");
  await boxes.nth(0).click({ force: true });
  await boxes.nth(20).click({ force: true, modifiers: ["Shift"] });
  await expect(page.getByTestId("meson-selection-count")).toHaveText("21 selected");
  await page.getByTestId("meson-bulk-download").click();
  await page.getByTestId("meson-zip-build").click();
  await expect(page.getByTestId("meson-zip-queued")).toContainText("Building your zip");

  // Boson builds the zip in this process; Meson's meson.zip.ready becomes the notification.
  await expect.poll(async () => (await notifications(page)).length, { timeout: 30_000 }).toBe(before + 1);
  return (await notifications(page))[0];
}

test.describe("pw-meson-my-files-bulk", () => {
  // The first test of a server seeds 2,600 rows.
  test.describe.configure({ timeout: 180_000 });

  test("pw-meson-my-files-bulk-download-across-pages-happy", async ({ page }) => {
    await seedAuth(page, "bulk");
    await openList(page);

    await check(page, bulkId(2599));
    await check(page, bulkId(2598));
    await expect(page.getByTestId("meson-selection-count")).toHaveText("2 selected");
    // The selection toolbar stands in for search and filters.
    await expect(page.getByTestId("meson-file-search")).toHaveCount(0);

    await page.getByTestId("orbital-paginator").getByRole("button", { name: "2", exact: true }).click();
    await expect(page.getByTestId("meson-files-count")).toHaveText("51–100 of 2,600 files");
    await expect(page.getByTestId("meson-files-table")).toHaveAttribute("data-loading", "false");
    const quarantined = (await row(page, bulkId(2500)).getByTestId("meson-file-link").textContent()) ?? "";
    expect(quarantined).toContain("2500");
    await check(page, bulkId(2549));
    await check(page, bulkId(2500));
    await expect(page.getByTestId("meson-selection-count")).toHaveText("4 selected");

    // Back on page 1 the earlier checks are still there.
    await page.getByTestId("orbital-paginator").getByRole("button", { name: "1", exact: true }).click();
    await expect(page.getByTestId("meson-files-count")).toHaveText("1–50 of 2,600 files");
    await expect(row(page, bulkId(2599)).locator("input[type=checkbox]")).toBeChecked();
    await expect(page.getByTestId("meson-selection-count")).toHaveText("4 selected");

    await page.getByTestId("meson-bulk-download").click();
    const ready = page.getByTestId("meson-zip-ready");
    await expect(ready).toContainText(/my-files-\d{4}-\d{2}-\d{2}\.zip is ready: 3 files/);
    await expect(page.getByTestId("meson-zip-left-out")).toHaveText(
      `1 quarantined file was left out: ${quarantined}.`,
    );
    const downloadEvent = page.waitForEvent("download");
    await page.getByTestId("meson-zip-save").click();
    const download = await downloadEvent;
    expect(download.suggestedFilename()).toMatch(/^my-files-\d{4}-\d{2}-\d{2}\.zip$/);
    await expect(page.getByTestId("meson-download-dialog")).toBeHidden();
  });

  test("pw-meson-my-files-bulk-filter-clears-selection-sad", async ({ page }) => {
    await seedAuth(page, "bulk");
    await openList(page);
    await page.getByTestId("meson-filters-open").click();
    const drawer = page.getByTestId("meson-filters-drawer");
    await drawer.getByTestId("meson-filter-type-pdf").getByRole("checkbox").check();
    await drawer.getByTestId("meson-filters-apply").click();
    await expect(page).toHaveURL(/[?&]type=pdf\b/);
    await expect(page.getByTestId("meson-files-count")).toHaveText("1–50 of 520 files");

    await page.getByTestId("meson-files-table").locator("tbody input[type=checkbox]").first().click({ force: true });
    await expect(page.getByTestId("meson-selection-count")).toHaveText("1 selected");

    // Back to the unfiltered list: a different filter, so the selection goes.
    await page.goBack();
    await expect(page).not.toHaveURL(/[?&]type=/);
    await expect(page.getByTestId("meson-files-count")).toHaveText("1–50 of 2,600 files");
    await expect(page.getByTestId("meson-selection-bar")).toHaveCount(0);
    await expect(page.getByTestId("meson-file-search")).toBeVisible();
  });

  test("pw-meson-my-files-bulk-background-zip-happy", async ({ page }) => {
    await seedAuth(page, "bulk");
    await openList(page);
    const boxes = page.getByTestId("meson-files-table").locator("tbody input[type=checkbox]");
    await boxes.nth(0).click({ force: true });
    await boxes.nth(20).click({ force: true, modifiers: ["Shift"] });
    await expect(page.getByTestId("meson-selection-count")).toHaveText("21 selected");

    await page.getByTestId("meson-bulk-download").click();
    const ask = page.getByTestId("meson-zip-background");
    await expect(ask).toContainText(/^21 files, .+\. A zip this size takes a few minutes to build\./);
    await expect(ask).toContainText(
      "You'll get a notification with the link when it's ready. The link works for 24 hours.",
    );
    await expect(page.getByTestId("meson-zip-build")).toHaveText("Build the zip");
    await page.getByTestId("meson-zip-close").click();
    await expect(page.getByTestId("meson-download-dialog")).toBeHidden();
    await expect(page.getByTestId("meson-selection-count")).toHaveText("21 selected");
  });

  test("pw-meson-my-files-bulk-background-zip-notify-happy", async ({ page }) => {
    const ready = await buildBackgroundZip(page);
    expect(ready.kind).toBe("meson.zip_ready");
    expect(ready.title).toBe("Your zip is ready");
    expect(ready.message).toBe("21 files in one zip. The link works for 24 hours.");
    expect(ready.url).toMatch(/^\/meson\/zips\/[0-9a-f-]+$/);

    // The notification's link downloads the zip.
    const res = await page.request.get(ready.url!);
    expect(res.status()).toBe(200);
    expect(res.headers()["content-type"]).toBe("application/zip");
    expect(res.headers()["content-disposition"]).toMatch(
      /^attachment; filename="my-files-\d{4}-\d{2}-\d{2}\.zip"$/,
    );
    const body = await res.body();
    expect(body.subarray(0, 2).toString()).toBe("PK");
  });

  test("pw-meson-my-files-bulk-zip-link-other-user-sad", async ({ page }) => {
    const ready = await buildBackgroundZip(page);
    const url = ready.url!;

    // Someone else gets the same answer as for a zip that doesn't exist.
    await seedAuth(page, "peer");
    const theirs = await page.request.get(url);
    expect(theirs.status()).toBe(404);
    const missing = await page.request.get("/meson/zips/00000000-0000-0000-0000-000000000000");
    expect(missing.status()).toBe(404);

    // Signed out, the link asks for a sign-in.
    await seedAuth(page, "anonymous");
    expect((await page.request.get(url)).status()).toBe(401);

    // The owner still gets it.
    await seedAuth(page, "bulk");
    expect((await page.request.get(url)).status()).toBe(200);
  });

  test("pw-meson-my-files-bulk-delete-refused-sad", async ({ page }) => {
    const seeded = await seedAuth(page, "owner", ["plain", "quarantined", "keep"]);
    const plain = seeded.fresh.plain!;
    const flagged = seeded.fresh.quarantined!;
    const keep = seeded.fresh.keep!;
    await openList(page);

    for (const id of [plain, flagged, keep]) {
      await check(page, id);
    }
    await expect(page.getByTestId("meson-selection-count")).toHaveText("3 selected");
    await page.getByTestId("meson-bulk-delete").click();
    const dialog = page.getByTestId("meson-delete-dialog");
    await expect(dialog.getByTestId("meson-delete-files")).toContainText("keep-receipt.png");
    await expect(dialog).toContainText("can't be undone");
    await page.getByTestId("meson-delete-confirm").click();

    await expect(page.getByTestId("meson-delete-summary")).toHaveText("2 deleted, 1 kept");
    const refused = page.getByTestId("meson-delete-refused");
    await expect(refused).toContainText("kept keep-receipt.png");
    await expect(refused).toContainText("This test file is marked keep.");
    await expect(page.getByTestId("meson-delete-results")).toContainText("Kept by");
    await page.getByTestId("meson-delete-cancel").click();
    await expect(dialog).toBeHidden();

    // The list refetched in place: the deleted rows are gone, the kept one stays selected.
    await expect(row(page, plain)).toHaveCount(0);
    await expect(row(page, flagged)).toHaveCount(0);
    await expect(row(page, keep)).toBeVisible();
    await expect(page.getByTestId("meson-selection-count")).toHaveText("1 selected");
    await expect(page).toHaveURL(/\/meson$/);
  });

  test("pw-meson-my-files-bulk-delete-happy", async ({ page }) => {
    const seeded = await seedAuth(page, "owner", ["plain", "quarantined"]);
    const plain = seeded.fresh.plain!;
    const flagged = seeded.fresh.quarantined!;
    await openList(page);

    await check(page, plain);
    await check(page, flagged);
    await page.getByTestId("meson-bulk-delete").click();
    await expect(page.getByTestId("meson-delete-dialog")).toContainText("removes the locked copies");
    await page.getByTestId("meson-delete-confirm").click();
    await expect(page.getByTestId("meson-delete-dialog")).toBeHidden();

    const notice = page.getByTestId("meson-bulk-deleted");
    await expect(notice).toContainText("2 files deleted");
    await expect(notice).toContainText("They're gone from My Files and from the apps that stored them.");
    await expect(row(page, plain)).toHaveCount(0);
    await expect(page.getByTestId("meson-selection-bar")).toHaveCount(0);
    await page.getByTestId("meson-bulk-deleted-done").click();
    await expect(notice).toHaveCount(0);
  });
});
