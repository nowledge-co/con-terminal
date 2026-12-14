// Run with Playwright installed: node scripts/ci/test-mobile-pairing.mjs.
// Pass --webkit to exercise WebKit; PAIRING_SCREENSHOTS optionally saves fixtures.
import assert from "node:assert/strict";
import { readFile, mkdir } from "node:fs/promises";
import { createServer } from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
const { chromium, webkit } = await import(process.env.PLAYWRIGHT_MODULE ?? "playwright");
const web = fileURLToPath(new URL("../../crates/con-remote/web/", import.meta.url));
const types = { ".mjs": "text/javascript", ".png": "image/png", ".css": "text/css", ".html": "text/html" };
const server = createServer(async (req, res) => {
  const file = req.url === "/" ? "index.html" : req.url.replace(/^\/assets\//, "");
  if (!/^[\w.-]+$/.test(file)) { res.writeHead(404).end(); return; }
  try {
    const data = await readFile(path.join(web, file));
    res.writeHead(200, { "Content-Type": types[path.extname(file)] ?? "application/octet-stream" }).end(data);
  } catch { res.writeHead(404).end(); }
});
await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
const origin = "http://127.0.0.1:" + server.address().port;
const engine = process.argv.includes("--webkit") ? webkit : chromium;
const browser = await engine.launch();
try {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  let responses = [], requests = [], paired = false, canceled;
  await page.route("**/api/**", async route => {
    const pathname = new URL(route.request().url()).pathname;
    if (pathname === "/api/pair") {
      const data = route.request().postDataJSON();
      if (route.request().method() === "DELETE") {
        canceled = data;
        return route.fulfill({ status: 204 });
      }
      requests.push(data);
      const status = responses.shift() ?? 202;
      if (status === 200) paired = true;
      return route.fulfill({ status, json: status === 202 ? { confirmation: "042273" } : { device_id: "paired-test-device" } });
    }
    if (pathname === "/api/workspace" && paired) return route.fulfill({ json: { windows: [] } });
    if (pathname === "/api/workspace") return route.fulfill({ status: 401, json: { connection_error: "credential_missing" } });
    return route.fulfill({ status: 403, json: {} });
  });
  const code = "x".repeat(43);
  const scan = async () => {
    await page.goto(origin + "/#pair=" + code);
    await page.waitForFunction(() => !location.hash && document.querySelector("#pair-entry").hidden);
  };
  const visible = id => page.locator("#" + id).waitFor({ state: "visible", timeout: 6000 });
  async function screenshot(name) {
    if (!process.env.PAIRING_SCREENSHOTS) return;
    await mkdir(process.env.PAIRING_SCREENSHOTS, { recursive: true });
    await page.screenshot({ path: path.join(process.env.PAIRING_SCREENSHOTS, engine.name() + "-" + name + ".png") });
  }
  await scan();
  await visible("pair-button");
  assert.equal(new URL(page.url()).hash, "");
  assert.equal(await page.locator("#code").isVisible(), false);
  assert.equal(requests.length, 0);
  await screenshot("invitation");
  responses = [503, 202, 202, 200];
  await page.locator("#pair-button").click();
  await visible("pair-number");
  assert.equal(await page.locator("#pair-number").innerText(), "042 273");
  assert.match(await page.locator("#pair-spoken").innerText(), /0, 4, 2, 2, 7, 3/);
  assert.equal(await page.evaluate(() => document.activeElement.id), "pair-confirmation");
  await screenshot("waiting");
  await visible("workspace");
  assert.equal(await page.evaluate(() => document.activeElement.id), "terminal-title");
  assert.equal(requests.length, 4);
  assert.equal(new Set(requests.map(r => r.proof)).size, 1);
  assert.match(requests[0].proof, /^[\w-]{43}$/);

  paired = false;
  await page.goto(origin);
  await visible("code");
  await page.locator("#code").fill("https://other.invalid/#pair=" + code);
  await page.locator("#pair-button").click();
  await visible("pair-error");
  assert.equal(await page.locator("#code").getAttribute("aria-invalid"), "true");
  assert.equal(requests.length, 4);
  await page.locator("#code").fill(origin + "/#pair=" + code);
  await page.locator("#pair-button").click();
  await visible("pair-number");
  await page.locator("#pair-cancel").click();
  await visible("code");
  await page.waitForTimeout(1350);
  assert.deepEqual(canceled, requests.at(-1));
  assert.equal(requests.length, 5);
  assert.equal(await page.locator("#pair-confirmation").isVisible(), false);

  await page.emulateMedia({ colorScheme: "dark", reducedMotion: "reduce" });
  await page.setViewportSize({ width: 844, height: 390 });
  responses = [403];
  await scan();
  await page.locator("#pair-button").click();
  await visible("pair-sessions");
  assert.equal(await page.locator("#pair-button").isEnabled(), true);
  assert.equal(await page.locator("#code").inputValue(), "");
  assert.equal(await page.locator("#workspace").isVisible(), false);
  await screenshot("expired-landscape");
  paired = true;
  await page.locator("#pair-sessions").click();
  await visible("workspace");
  // A zero-width first track must not swallow the terminal or its reopen button.
  await page.setViewportSize({ width: 841, height: 701 });
  const toggle = page.locator("#sessions-toggle");
  await page.locator("body[data-docked-terminal]").waitFor();
  const width = async () => (await page.locator("#terminal").boundingBox()).width;
  const split = await width();
  await toggle.click({ timeout: 3000 });
  assert.equal(await toggle.getAttribute("aria-expanded"), "false");
  assert.ok(await width() > split, "hiding Sessions should widen the terminal");
  await toggle.click({ timeout: 3000 });
  assert.equal(await toggle.getAttribute("aria-expanded"), "true");
  assert.equal(await width(), split);
  assert.deepEqual(errors, []);
  console.log(engine.name(), "pairing passed: consent, retry, comparison, focus, cancellation, expiry and existing session");
} finally {
  await browser.close();
  server.close();
}
