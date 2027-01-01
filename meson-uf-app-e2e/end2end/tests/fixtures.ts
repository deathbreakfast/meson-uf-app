import { test as base, expect, type Page } from "@playwright/test";

export type SeedAuthKind =
  | "anonymous"
  | "owner"
  | "peer"
  | "unverified"
  | "broken_session"
  | "site_owner"
  /** Owns 2,600 files; seeding this kind seeds them (once per server). */
  | "bulk"
  /** Signed in with no files. */
  | "empty";

export type SeedFixtures = {
  owner_image_file_id: string;
  owner_text_file_id: string;
  peer_file_id: string;
  owner_scanning_file_id: string;
  owner_slow_scan_file_id: string;
  owner_quarantined_file_id: string;
  owner_big_file_id: string;
  owner_pdf_file_id: string;
};

/** New deletable rows a spec can ask for (`keep` is refused by its app; `scanning` is finished by `promoteFile`; `big` and `big-keep` claim 64 MB). */
export type FreshKind = "plain" | "quarantined" | "keep" | "scanning" | "big" | "big-keep";

export async function seedAuth(
  page: Page,
  auth: SeedAuthKind,
  fresh: FreshKind[] = [],
  opts: { help_tour?: boolean } = {},
) {
  const res = await page.request.post("/api/test/seed-data", {
    data: { auth, fresh, bulk: auth === "bulk", help_tour: opts.help_tour ?? false },
  });
  expect(res.ok()).toBeTruthy();
  return res.json() as Promise<{
    ok: boolean;
    auth: string;
    fixtures: SeedFixtures;
    fresh: Partial<Record<FreshKind, string>>;
  }>;
}

async function bootState(page: Page): Promise<"ready" | "error" | "loading"> {
  return page.evaluate(() => {
    const html = document.documentElement;
    if (html.getAttribute("data-orbital-hydrated") === "true") {
      return "ready";
    }
    if (html.getAttribute("data-orbital-boot-state") === "error") {
      return "error";
    }
    return "loading";
  });
}

/**
 * Orbital can set boot `error` from a non-WASM `unhandledrejection` before
 * wasm finishes downloading. When wasm is actually complete, clear the error
 * bit and re-invoke dismiss rather than reloading (see gauge-uf-app-e2e for
 * the CI evidence this recovers from).
 */
async function clearFalsePositiveBootError(page: Page): Promise<boolean> {
  return page.evaluate(() => {
    const html = document.documentElement;
    if (html.getAttribute("data-orbital-hydrated") === "true") {
      return true;
    }
    if (html.getAttribute("data-orbital-boot-state") !== "error") {
      return false;
    }
    const progress = (
      window as unknown as {
        __orbitalBootProgress?: { steps?: { wasm?: string } };
        __orbitalBootDismissOverlay?: () => void;
      }
    );
    const wasmComplete =
      progress.__orbitalBootProgress?.steps?.wasm === "complete" ||
      document.querySelectorAll(".orbital-boot-step--complete").length >= 4;
    const shellReady = !!document.querySelector("main");
    if (!wasmComplete || !shellReady) {
      return false;
    }
    html.removeAttribute("data-orbital-boot-state");
    if (typeof progress.__orbitalBootDismissOverlay === "function") {
      progress.__orbitalBootDismissOverlay();
    }
    if (html.getAttribute("data-orbital-hydrated") !== "true") {
      html.setAttribute("data-orbital-hydrated", "true");
      document.getElementById("orbital-boot-overlay")?.remove();
    }
    return true;
  });
}

/**
 * Wait for Orbital hydrate. On terminal boot `error`, wait for wasm to finish
 * under a false-positive error before reloading. Never reload while `loading`.
 */
export async function waitForHydrated(page: Page, timeoutMs = 180_000) {
  const deadline = Date.now() + timeoutMs;
  let refreshes = 0;
  const maxRefreshes = 3;

  while (Date.now() < deadline) {
    const state = await bootState(page);
    if (state === "ready") {
      break;
    }
    if (state === "error") {
      if (await clearFalsePositiveBootError(page)) {
        break;
      }
      const waitUntil = Math.min(Date.now() + 30_000, deadline);
      let recovered = false;
      while (Date.now() < waitUntil) {
        await page.waitForTimeout(500);
        if ((await bootState(page)) === "ready") {
          recovered = true;
          break;
        }
        if (await clearFalsePositiveBootError(page)) {
          recovered = true;
          break;
        }
      }
      if (recovered) {
        break;
      }
      if (refreshes >= maxRefreshes) {
        break;
      }
      refreshes += 1;
      await page.waitForTimeout(1_500);
      await page.reload({ waitUntil: "load" });
      continue;
    }
    await page.waitForTimeout(500);
  }

  if ((await bootState(page)) === "error") {
    await clearFalsePositiveBootError(page);
  }

  await expect
    .poll(async () => bootState(page), { timeout: 10_000 })
    .toBe("ready");
  await expect(page.getByTestId("orbital-boot-overlay")).toHaveCount(0, {
    timeout: 60_000,
  });
  await expect(page.getByTestId("e2e-auth-bootstrap")).toBeAttached({
    timeout: 30_000,
  });
}

export async function expectNoHorizontalOverflow(page: Page) {
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
}

/** Every Meson Help step, as the player's `localStorage` list of seen steps. */
export const MESON_HELP_STEPS_SEEN = [
  ["/meson", "meson-search", "meson-file-search"],
  ["/meson", "meson-filters", "meson-filters-open"],
  ["/meson", "meson-group-by", "meson-group-by"],
  ["/meson", "meson-storage-line", "my-files-storage-summary"],
  ["/meson", "meson-selection", "meson-selection-bar"],
  ["/meson/files/:id", "meson-file-open", "meson-file-open"],
  ["/meson/files/:id", "meson-file-download", "meson-file-download"],
  ["/meson/files/:id", "meson-file-scan", "meson-file-scan-badge"],
  ["/meson/storage", "meson-storage-stats", "storage-stats"],
  ["/meson/storage", "meson-storage-how", "storage-how"],
  ["/meson/storage", "meson-storage-everyone", "storage-everyone-tab"],
  ["/meson/storage", "meson-storage-settings", "storage-change-settings"],
].map(([route, feature_highlight, spotlight]) => ({ route, feature_highlight, spotlight, replay: false }));

/**
 * Every page marks the Help tours seen, so other specs stay quiet. A Help spec sets
 * `test.use({ helpTours: true })` to clear the seen list once per tab instead.
 */
export const test = base.extend<{ helpTours: boolean }>({
  helpTours: [false, { option: true }],
  page: async ({ page, helpTours }, use) => {
    await page.addInitScript(
      ([enableTour, seenSteps]) => {
        try {
          if (enableTour) {
            if (!sessionStorage.getItem("uf.help.e2e_tour_cleared")) {
              localStorage.removeItem("uf.help.tour_steps");
              sessionStorage.setItem("uf.help.e2e_tour_cleared", "1");
            }
            return;
          }
          localStorage.setItem("uf.help.tour_steps", JSON.stringify(seenSteps));
        } catch {
          /* storage unavailable: nothing to seed */
        }
      },
      [helpTours, MESON_HELP_STEPS_SEEN] as const,
    );
    await use(page);
  },
});
export { expect };

/** Finish a scanning file's virus scan as Clean; the page learns over Photon. */
export async function promoteFile(page: Page, id: string) {
  const res = await page.request.post("/api/test/promote-file", { data: { id } });
  expect(res.status()).toBe(204);
}
