import { expect, seedAuth, test, waitForHydrated } from "./fixtures";
import type { Page } from "@playwright/test";

// The `bulk` user's 2,600 rows split evenly between `e2e_meson_file`
// ("Meson test files") and `e2e_meson_owned_file` ("Meson owned test files"),
// one an hour from 2026-01-01T00:00Z: 744 in January, 672 in February, 744 in
// March and 440 in April.

async function openList(page: Page, query = "") {
  await seedAuth(page, "bulk");
  await page.goto(`/meson${query}`);
  await waitForHydrated(page);
}

function group(page: Page, key: string) {
  return page.locator(`[data-testid="meson-group"][data-group="${key}"]`);
}

function header(page: Page, key: string) {
  return page.locator(`[data-testid="meson-group-header"][data-group="${key}"]`);
}

test.describe("pw-meson-my-files-grouped", () => {
  // The first test of a server seeds 2,600 rows.
  test.describe.configure({ timeout: 180_000 });

  test("pw-meson-my-files-grouped-by-app-happy", async ({ page }) => {
    await openList(page);
    await expect(page.getByTestId("meson-files-table")).toHaveAttribute("data-loading", "false");
    await page.getByTestId("meson-group-by").locator("select").selectOption("app");
    await expect(page).toHaveURL(/[?&]group=app\b/);
    await expect(page.getByTestId("meson-grouped")).toHaveAttribute("data-loading", "false");

    await expect(page.getByTestId("meson-group-header")).toHaveCount(2);
    await expect(header(page, "e2e_meson_owned_file")).toHaveText(/^Meson owned test files · 1,300 files · .+B$/);
    await expect(header(page, "e2e_meson_file")).toHaveText(/^Meson test files · 1,300 files · .+B$/);

    // The first group opens with its first rows; the second opens on click.
    await expect(group(page, "e2e_meson_owned_file").getByTestId("meson-group-file")).toHaveCount(5);
    await header(page, "e2e_meson_file").click();
    const second = group(page, "e2e_meson_file");
    await expect(second.getByTestId("meson-group-file")).toHaveCount(5);

    // Reloading keeps the grouping.
    await page.reload();
    await waitForHydrated(page);
    await expect(page.getByTestId("meson-group-header")).toHaveCount(2);

    await header(page, "e2e_meson_file").click();
    await expect(second.getByTestId("meson-group-see-all")).toHaveText("See all 1,300 in Meson test files");
    await second.getByTestId("meson-group-see-all").getByRole("link").click();
    await expect(page).toHaveURL(/[?&]app=e2e_meson_file\b/);
    await expect(page).not.toHaveURL(/[?&]group=/);
    await expect(page.getByTestId("meson-files-count")).toHaveText("1–50 of 1,300 files");
  });

  test("pw-meson-my-files-grouped-by-month-happy", async ({ page }) => {
    await openList(page, "?group=month");
    await expect(page.getByTestId("meson-grouped")).toHaveAttribute("data-loading", "false");
    const headers = page.getByTestId("meson-group-header");
    await expect(headers).toHaveCount(4);
    await expect(headers.nth(0)).toHaveText(/^April 2026 · 440 files · /);
    await expect(headers.nth(1)).toHaveText(/^March 2026 · 744 files · /);
    await expect(headers.nth(2)).toHaveText(/^February 2026 · 672 files · /);
    await expect(headers.nth(3)).toHaveText(/^January 2026 · 744 files · /);
    await expect(page.getByTestId("meson-group-by").locator("select")).toHaveValue("month");

    await header(page, "2026-03").click();
    const march = group(page, "2026-03");
    await expect(march.getByTestId("meson-group-file")).toHaveCount(5);
    await expect(march.getByTestId("meson-group-see-all")).toHaveText("See all 744 from March");
    await march.getByTestId("meson-group-see-all").getByRole("link").click();
    await expect(page).toHaveURL(/[?&]from=2026-03-01\b/);
    await expect(page).toHaveURL(/[?&]to=2026-03-31\b/);
    await expect(page.getByTestId("meson-files-count")).toHaveText("1–50 of 744 files");
  });

  test("pw-meson-my-files-grouped-none-sad", async ({ page }) => {
    await openList(page, "?group=month&q=zzz-nothing");
    await expect(page.getByTestId("meson-grouped")).toHaveAttribute("data-loading", "false");
    await expect(page.getByTestId("meson-no-match")).toContainText("No files match “zzz-nothing”");
    await expect(page.getByTestId("meson-group-header")).toHaveCount(0);
  });
});
