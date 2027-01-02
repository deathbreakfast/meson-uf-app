import { test, expect, seedAuth, waitForHydrated } from "./fixtures";
import type { Page } from "@playwright/test";

// Help tours (`meson-app/src/help_steps`). Every other spec marks the tours seen (see `test` in
// fixtures.ts); this one asks for them with `helpTours` and resets the persona's saved progress
// on the server through `help_tour` on the seed call.

test.use({ helpTours: true });
test.setTimeout(90_000);

const GB = 1_000_000_000;

function footer(page: Page) {
  return page.locator('[data-testid="spotlight-footer"]:visible');
}

/** Show the current step's body and its target, then press Next. */
async function step(page: Page, testid: string, target: string) {
  await expect(page.getByTestId(testid)).toBeVisible({ timeout: 60_000 });
  await expect(page.locator(`#${target}`)).toBeVisible();
  await footer(page).getByTestId("spotlight-tour-next").click();
}

/** After the tour closes, a reload must not start it again. */
async function expectTourStaysDone(page: Page, firstStep: string, pageTestid: string) {
  await expect(footer(page)).toHaveCount(0, { timeout: 30_000 });
  // Progress saves to the server in the background; let it land before reloading.
  await page.waitForLoadState("networkidle");
  await page.reload({ waitUntil: "domcontentloaded" });
  await waitForHydrated(page);
  await expect(page.getByTestId(pageTestid)).toBeVisible();
  await page.waitForLoadState("networkidle");
  await expect(page.getByTestId(firstStep)).toBeHidden();
}

async function walkMyFilesTour(page: Page) {
  await seedAuth(page, "owner", [], { help_tour: true });
  await page.goto("/meson", { waitUntil: "domcontentloaded" });
  await waitForHydrated(page);
  await expect(page.getByTestId("meson-files-table")).toHaveAttribute("data-loading", "false");

  await step(page, "help-step-meson-search", "meson-file-search");
  await step(page, "help-step-meson-filters", "meson-filters-open");
  await step(page, "help-step-meson-group-by", "meson-group-by");
  await step(page, "help-step-meson-storage-line", "my-files-storage-summary");
  // The last step waits for a selection.
  await expect(page.getByTestId("help-step-meson-selection")).toBeHidden();
  await page
    .getByTestId("meson-files-table")
    .locator("tbody input[type=checkbox]")
    .first()
    .click({ force: true });
  await step(page, "help-step-meson-selection", "meson-selection-bar");
  await expectTourStaysDone(page, "help-step-meson-search", "meson-my-files");
}

test.describe("pw-meson-help-tour", () => {
  test("pw-meson-help-tour-my-files-happy", async ({ page }) => {
    await walkMyFilesTour(page);
  });

  test("pw-meson-help-tour-my-files-phone-happy", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 800 });
    await walkMyFilesTour(page);
  });

  test("pw-meson-help-tour-file-page-happy", async ({ page }) => {
    const seeded = await seedAuth(page, "owner", [], { help_tour: true });
    await page.goto(`/meson/files/${encodeURIComponent(seeded.fixtures.owner_image_file_id)}`, {
      waitUntil: "domcontentloaded",
    });
    await waitForHydrated(page);
    await expect(page.getByTestId("meson-file-title")).toBeVisible();

    await step(page, "help-step-meson-file-open", "meson-file-open");
    await step(page, "help-step-meson-file-download", "meson-file-download");
    await step(page, "help-step-meson-file-scan", "meson-file-scan-badge");
    await expectTourStaysDone(page, "help-step-meson-file-open", "meson-file-detail");
  });

  test("pw-meson-help-tour-file-page-quarantined-happy", async ({ page }) => {
    const seeded = await seedAuth(page, "owner", [], { help_tour: true });
    await page.goto(
      `/meson/files/${encodeURIComponent(seeded.fixtures.owner_quarantined_file_id)}`,
      { waitUntil: "domcontentloaded" },
    );
    await waitForHydrated(page);
    await expect(page.getByTestId("meson-file-quarantined")).toBeVisible();
    await step(page, "help-step-meson-file-open", "meson-file-open");
    await step(page, "help-step-meson-file-download", "meson-file-download");
    await expect(page.getByTestId("help-step-meson-file-scan")).toContainText("Quarantined");
    await expect(page.getByTestId("help-step-meson-file-scan")).toContainText("Scanning");
  });

  test("pw-meson-help-tour-storage-member-happy", async ({ page }) => {
    await seedStorage(page, "owner");
    await page.goto("/meson/storage", { waitUntil: "domcontentloaded" });
    await waitForHydrated(page);
    await expect(page.getByTestId("storage-stat-used")).toBeVisible();

    await step(page, "help-step-meson-storage-stats", "storage-stats");
    await step(page, "help-step-meson-storage-how", "storage-how");
    await expect(page.getByTestId("help-step-meson-storage-how")).toBeHidden();
    // Site owners' steps never show to a member.
    await expect(page.locator("#storage-everyone-tab")).toHaveCount(0);
    await expect(page.getByTestId("help-step-meson-storage-everyone")).toBeHidden();
    await expect(page.getByTestId("help-step-meson-storage-settings")).toBeHidden();
    await expect(footer(page)).toHaveCount(0, { timeout: 30_000 });
  });

  test("pw-meson-help-tour-storage-owner-happy", async ({ page }) => {
    await seedStorage(page, "site_owner");
    await page.goto("/meson/storage", { waitUntil: "domcontentloaded" });
    await waitForHydrated(page);
    await expect(page.getByTestId("storage-stat-used")).toBeVisible();

    await step(page, "help-step-meson-storage-stats", "storage-stats");
    await step(page, "help-step-meson-storage-how", "storage-how");
    await step(page, "help-step-meson-storage-everyone", "storage-everyone-tab");
    // Cost settings live on the Everyone tab.
    await page.locator("#storage-everyone-tab").click();
    await step(page, "help-step-meson-storage-settings", "storage-change-settings");
  });

  test("pw-meson-help-tour-seen-sad", async ({ page }) => {
    // Without `help_tour`, the seen list from a finished tour keeps the page quiet.
    await page.addInitScript(() => {
      localStorage.setItem(
        "uf.help.tour_steps",
        JSON.stringify(
          ["meson-search", "meson-filters", "meson-group-by", "meson-storage-line", "meson-selection"].map(
            (feature_highlight) => ({ route: "/meson", feature_highlight, replay: false }),
          ),
        ),
      );
    });
    await seedAuth(page, "owner");
    await page.goto("/meson", { waitUntil: "domcontentloaded" });
    await waitForHydrated(page);
    await expect(page.getByTestId("meson-my-files")).toBeVisible();
    await page.waitForLoadState("networkidle");
    await expect(footer(page)).toHaveCount(0);
    await expect(page.getByTestId("help-step-meson-search")).toBeHidden();
  });
});

/** One daily run with a site total, the `owner` and the site owner's rows, plus a price. */
async function seedStorage(page: Page, auth: "owner" | "site_owner") {
  const res = await page.request.post("/api/test/seed-data", {
    data: {
      auth,
      help_tour: true,
      storage: {
        partitions: [
          {
            hours_old: 2,
            run_id: "help",
            rows: [
              { owner_kind: "site", owner_id: "all", files: 1000, bytes: 40 * GB, copies_reported: 3 },
              { owner_kind: "user", owner_id: "owner", files: 120, bytes: 18 * GB },
              { owner_kind: "user", owner_id: "owner", app_table: "finance", files: 100, bytes: 14 * GB },
              { owner_kind: "user", owner_id: "siteowner", files: 40, bytes: 2 * GB },
              { owner_kind: "user", owner_id: "siteowner", app_table: "finance", files: 40, bytes: 2 * GB },
            ],
          },
        ],
        settings: { copies_override: null, price_per_gb_month: 0.023 },
        last_run: null,
      },
    },
  });
  expect(res.ok()).toBeTruthy();
}
