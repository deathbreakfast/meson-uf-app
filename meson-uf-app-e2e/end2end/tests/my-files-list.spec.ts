import { expect, expectNoHorizontalOverflow, seedAuth, test, waitForHydrated } from "./fixtures";

// The `bulk` user owns 2,600 files across two File tables (see
// `seed_bulk_files` in e2e_valence.rs): names cycle receipt-/invoice-/photo-/
// notes-<i>, types cycle png/pdf/txt/jpg/csv, every 100th is quarantined and
// every 100th + 50 is still scanning.
const TOTAL = "2,600";

test.describe("pw-meson-my-files-list", () => {
  // The first test of a server seeds 2,600 rows.
  test.describe.configure({ timeout: 180_000 });

  async function openList(page: import("@playwright/test").Page, query = "") {
    await seedAuth(page, "bulk");
    await page.goto(`/meson${query}`);
    await waitForHydrated(page);
    await expect(page.getByTestId("meson-files-table")).toHaveAttribute("data-loading", "false");
  }

  async function sizes(page: import("@playwright/test").Page): Promise<number[]> {
    const cells = page.getByTestId("meson-file-size");
    const all = await cells.evaluateAll((els) => els.map((el) => Number(el.getAttribute("data-bytes"))));
    return all;
  }

  test("pw-meson-my-files-list-paging-happy", async ({ page }) => {
    await openList(page);
    await expect(page.getByTestId("meson-files-count")).toHaveText(`1–50 of ${TOTAL} files`);
    await expect(page.getByTestId("meson-file-link")).toHaveCount(50);

    const firstPage = await page.getByTestId("meson-file-link").first().textContent();
    await page.getByTestId("orbital-paginator").getByRole("button", { name: "2", exact: true }).click();
    await expect(page).toHaveURL(/[?&]page=2\b/);
    await expect(page.getByTestId("meson-files-count")).toHaveText(`51–100 of ${TOTAL} files`);
    await expect(page.getByTestId("meson-file-link").first()).not.toHaveText(firstPage ?? "");

    // A deep link to page 2 opens on page 2.
    await page.goto("/meson?page=2");
    await waitForHydrated(page);
    await expect(page.getByTestId("meson-files-count")).toHaveText(`51–100 of ${TOTAL} files`);
  });

  test("pw-meson-my-files-list-sort-by-size-happy", async ({ page }) => {
    await openList(page);
    await page.getByTestId("data-table-header-size").locator(".orbital-data-table__sortable").click();
    await expect(page).toHaveURL(/[?&]sort=size\b/);
    await expect(page.getByTestId("meson-files-table")).toHaveAttribute("data-loading", "false");
    const desc = !/[?&]dir=asc\b/.test(page.url());
    const got = await sizes(page);
    expect(got.length).toBe(50);
    const sorted = [...got].sort((a, b) => (desc ? b - a : a - b));
    expect(got).toEqual(sorted);
  });

  test("pw-meson-my-files-list-search-typeahead-happy", async ({ page }) => {
    await openList(page);
    const box = page.getByTestId("meson-file-search").getByRole("textbox", { name: "Search file names" });
    await box.fill("r");
    // One character: no suggestions yet.
    await expect(page.getByTestId("meson-search-suggestion")).toHaveCount(0);
    await box.fill("rec");
    await expect(page.getByTestId("meson-search-suggestion")).toHaveCount(3);
    await expect(page.getByTestId("meson-search-see-all")).toHaveText("See all 650 files named “rec”");
    await page.getByTestId("meson-search-see-all").click();
    await expect(page).toHaveURL(/[?&]q=rec\b/);
    await expect(page.getByTestId("meson-files-count")).toHaveText("1–50 of 650 files");
    for (const name of await page.getByTestId("meson-file-link").allTextContents()) {
      expect(name).toContain("rec");
    }
  });

  test("pw-meson-my-files-list-filter-tag-happy", async ({ page }) => {
    await openList(page);
    await page.getByTestId("meson-filters-open").click();
    const drawer = page.getByTestId("meson-filters-drawer");
    await expect(drawer).toBeVisible();
    const pdf = drawer.getByTestId("meson-filter-type-pdf");
    await expect(pdf).toContainText("PDFs (520)");
    await pdf.getByRole("checkbox").check();
    await expect(drawer.getByTestId("meson-filters-apply")).toHaveText("Show 520 files");
    await drawer.getByTestId("meson-filters-apply").click();

    await expect(page).toHaveURL(/[?&]type=pdf\b/);
    await expect(page.getByTestId("meson-files-count")).toHaveText("1–50 of 520 files");
    const tag = page.locator('[data-testid="meson-filter-tag"][data-filter="type:pdf"]');
    await expect(tag).toContainText("PDFs");
    await expect(page.getByTestId("meson-filters-open")).toHaveText("Filters (1)");

    await tag.getByRole("button", { name: "Remove PDFs" }).click();
    await expect(page.getByTestId("meson-filter-tag")).toHaveCount(0);
    await expect(page.getByTestId("meson-files-count")).toHaveText(`1–50 of ${TOTAL} files`);
  });

  test("pw-meson-my-files-list-no-match-sad", async ({ page }) => {
    await openList(page, "?q=zzz-nothing");
    await expect(page.getByTestId("meson-no-match")).toContainText("No files match “zzz-nothing”");
    await page.getByTestId("meson-clear-search").click();
    await expect(page).not.toHaveURL(/[?&]q=/);
    await expect(page.getByTestId("meson-files-count")).toHaveText(`1–50 of ${TOTAL} files`);
  });

  test("pw-meson-my-files-list-empty-sad", async ({ page }) => {
    await seedAuth(page, "empty");
    await page.goto("/meson");
    await waitForHydrated(page);
    const empty = page.getByTestId("meson-no-files");
    await expect(empty).toContainText("No files yet");
    await expect(empty.locator('a[href="/finance"]')).toContainText("Open Finance");
  });

  test.describe("utc", () => {
    test.use({ timezoneId: "UTC" });

    test("pw-meson-my-files-list-timestamp-happy", async ({ page }) => {
      // Oldest first, so the first row is bulk-0000 uploaded 2026-01-01T00:00Z.
      await openList(page, "?sort=uploaded&dir=asc");
      const cell = page.getByTestId("meson-file-uploaded").first();
      await expect(cell.locator("time")).toHaveAttribute("datetime", /^2026-01-01T00:00:00/);
      await cell.locator(".orbital-timestamp__trigger").hover();
      await expect(page.getByTestId("timestamp-card-utc").first()).toContainText("2026");
      await expect(page.getByTestId("timestamp-card-utc").first()).toBeVisible();
    });
  });

  test("pw-meson-my-files-list-select-no-remount-happy", async ({ page }) => {
    await openList(page);
    await page.evaluate(() => {
      document.querySelector('[data-testid="meson-files-table"]')?.setAttribute("data-probe", "kept");
    });
    await page.getByTestId("meson-row-more").first().click();
    await expect(page.getByTestId("meson-row-menu-items").first()).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("meson-files-table")).toHaveAttribute("data-probe", "kept");
  });

  test.describe("phone", () => {
    test.use({ viewport: { width: 390, height: 844 } });

    test("pw-meson-my-files-list-cards-happy", async ({ page }) => {
      await openList(page);
      await expect(page.getByTestId("data-table-list-view")).toBeVisible();
      await expect(page.locator('[data-testid^="data-table-list-card-"]')).toHaveCount(50);
      await expect(page.getByTestId("meson-files-count")).toHaveText(`1–50 of ${TOTAL} files`);
      await expectNoHorizontalOverflow(page);
    });
  });
});
