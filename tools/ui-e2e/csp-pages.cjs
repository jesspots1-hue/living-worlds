// Loads the built pages (dist/) with the app's real Content Security Policy
// from tauri.conf.json and checks that both start: a policy violation (such as
// Pixi's blob: worker) once left the wallpaper blank on Windows.
// Usage: node tools/ui-e2e/csp-pages.cjs <screenshot-dir>   (after `npm run build`)
const http = require("http");
const fs = require("fs");
const path = require("path");
const { chromium } = require("playwright");

const root = path.resolve(__dirname, "../..");
const out = process.argv[2] || "ui-e2e-results";
fs.mkdirSync(out, { recursive: true });
const csp = JSON.parse(fs.readFileSync(path.join(root, "src-tauri/tauri.conf.json"), "utf8")).app.security.csp;
const dist = path.join(root, "dist");
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json", ".png": "image/png" };
const server = http
  .createServer((q, s) => {
    const p = path.join(dist, decodeURIComponent(q.url.split("?")[0]));
    if (!p.startsWith(dist)) return s.writeHead(403).end();
    fs.readFile(p, (e, d) => {
      if (e) return s.writeHead(404).end();
      s.writeHead(200, { "content-type": types[path.extname(p)] || "application/octet-stream", "content-security-policy": csp });
      s.end(d);
    });
  })
  .listen(5180);

(async () => {
  const browser = await chromium.launch();
  let failed = 0;
  for (const page of ["wallpaper.html", "panel.html"]) {
    const p = await browser.newPage({ viewport: { width: 800, height: 600 } });
    const problems = [];
    p.on("console", (m) => m.type() === "error" && problems.push(m.text()));
    p.on("pageerror", (e) => problems.push(e.message));
    await p.goto(`http://localhost:5180/${page}`);
    const ready = await p.waitForSelector("body[data-ready=true]", { timeout: 20000 }).then(() => true, () => false);
    await p.waitForTimeout(500);
    await p.screenshot({ path: path.join(out, `csp-${page}.png`) });
    const ok = ready && problems.length === 0;
    if (!ok) failed++;
    console.log(`${ok ? "pass" : "FAIL"}  ${page} starts under the app's CSP${problems.length ? "  (" + problems.join(" | ").slice(0, 400) + ")" : ""}${ready ? "" : "  (never ready)"}`);
    await p.close();
  }
  await browser.close();
  server.close();
  process.exit(failed ? 1 : 0);
})();
