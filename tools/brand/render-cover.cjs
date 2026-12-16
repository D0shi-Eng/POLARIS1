// يرسم صورة غلاف README من tools/brand/cover.html بمتصفّح Chromium عبر Playwright.
// الخطّان: Inter وNoto Kufi Arabic (رخصة OFL) مثبّتان على الجهاز؛ الصورة وحدها تُودَع، لا الخطوط.
// الاستعمال: node tools/brand/render-cover.cjs   (يكتب docs/public/images/polaris-cover.png)
const path = require("node:path");
const { chromium } = require("playwright");

(async () => {
  const root = path.resolve(__dirname, "..", "..");
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1600, height: 800 }, deviceScaleFactor: 1 });
  await page.goto("file://" + path.join(root, "tools", "brand", "cover.html"));
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: path.join(root, "docs", "public", "images", "polaris-cover.png") });
  await browser.close();
})();
