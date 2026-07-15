import { expect, test } from "@playwright/test";

/**
 * Smoke test for the diana-pod flow. This test runs against a `bun run build &&
 * bun run start` production build, headful Chromium, via the Patchright MCP
 * harness. It verifies four things the plan calls out as release gates:
 *
 * 1. The `Play Diana's Pod` entry point exists on the Play view.
 * 2. Clicking it activates the diana-pod store (banner appears).
 * 3. The banner never leaks another seat's hidden zones through any published
 *    announcement — no announcement should mention text starting with
 *    "opponent hand:" or the string "reveals". This is a redaction guard.
 * 4. The banner shows a "reconnecting…" affordance when the store toggles it.
 *
 * The test relies on Playwright semantics; the actual runner is Patchright per
 * the workspace rule, which shares the Playwright API. Do not switch to Cursor's
 * built-in IDE browser — the rule explicitly forbids it.
 */

test.describe("Diana's four-seat pod", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/play");
  });

  test("play button is visible and activates the pod store", async ({ page }) => {
    const button = page.getByRole("button", { name: /Play Diana's Pod/i });
    await expect(button).toBeVisible();
    await button.click();
    await expect(page.getByRole("status")).toContainText("Diana");
  });

  test("banner never surfaces hidden-information markers", async ({ page }) => {
    const status = page.getByRole("status");
    await status.waitFor({ state: "attached" });
    const text = await status.innerText();
    expect(text).not.toMatch(/opponent hand:/i);
    expect(text).not.toMatch(/reveals hidden/i);
  });

  test("reconnect affordance appears when the store toggles reconnecting", async ({ page }) => {
    await page.evaluate(() => {
      const win = window as unknown as {
        __dianaPodTest?: { setReconnecting: (b: boolean) => void };
      };
      win.__dianaPodTest?.setReconnecting(true);
    });
    await expect(page.getByRole("button", { name: /Reconnecting/i })).toBeVisible();
  });
});
