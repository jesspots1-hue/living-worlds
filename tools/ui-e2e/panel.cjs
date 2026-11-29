// Interface test: drives the panel in Chromium against the real simulation
// (sim_devserver) and checks building placement, inspector, move, remove,
// cancel and the tabs. Usage: node tools/ui-e2e/panel.cjs <screenshot-dir>
// Needs `cargo build -p sim-core --bins` first, and free ports 8787 and 5173.
const { chromium } = require("playwright");
const { spawn } = require("child_process");
const path = require("path");
const fs = require("fs");

const out = process.argv[2] || "ui-e2e-results";
fs.mkdirSync(out, { recursive: true });
const root = path.resolve(__dirname, "../..");
const exe = path.join(root, "target/debug/sim_devserver" + (process.platform === "win32" ? ".exe" : ""));
const SIM = "http://127.0.0.1:8787";
const failures = [];
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "pass" : "FAIL"}  ${name}${detail ? "  (" + detail + ")" : ""}`);
  if (!ok) failures.push(name);
};
const sim = (cmd, args = {}) =>
  fetch(`${SIM}/invoke/${cmd}`, { method: "POST", body: JSON.stringify(args) }).then((r) => r.json());
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

(async () => {
  const server = spawn(exe, ["8787", "7", "3"], { stdio: "inherit" });
  const vite = spawn(process.execPath, [path.join(root, "node_modules/vite/bin/vite.js"), "--port", "5173", "--strictPort"], {
    cwd: root,
    stdio: "ignore",
  });
  let browser;
  try {
    for (let i = 0; i < 60; i++) {
      try {
        await fetch("http://localhost:5173/panel.html");
        await sim("get_world");
        break;
      } catch {
        await wait(500);
      }
    }
    browser = await chromium.launch();
    const p = await browser.newPage({ viewport: { width: 520, height: 800 } });
    const errors = [];
    p.on("pageerror", (e) => errors.push(e.message));
    await p.goto(`http://localhost:5173/panel.html?sim=${SIM}`);
    await p.waitForSelector("body[data-ready=true]", { timeout: 30000 });
    const box = await (await p.$(".world-view")).boundingBox();
    const at = (c, r) => p.evaluate(([c, r]) => window.__lw.tileToScreen(c, r), [c, r]);
    const tap = async (c, r) => {
      const pt = await at(c, r);
      await p.mouse.move(box.x + pt.x, box.y + pt.y);
      await p.mouse.down();
      await p.mouse.up();
      await wait(500);
    };
    {
      const pt = await at(12, 12);
      await p.mouse.move(box.x + pt.x, box.y + pt.y);
      for (let i = 0; i < 6; i++) {
        await p.mouse.wheel(0, -200);
        await wait(50);
      }
    }
    await sim("dev_grant", { wood: 200, essence: 40, water: 100, sunlight: 100 });
    await wait(1500);
    await p.screenshot({ path: `${out}/1-build.png` });

    check("resource bar shows wood", Number(await p.textContent("[data-resource=wood] b")) >= 200);
    check("build cards listed", (await p.$$("button.card.build")).length === 8);

    await p.click("button.card.build[data-kind=lantern]");
    check("choosing a building starts placement", (await p.getAttribute(".bar.placing", "data-state")) === "choosing");

    // Find a free spot; blocked spots must say why.
    let spot = null;
    let blockedMsg = "";
    for (let c = 8; c < 18 && !spot; c++) {
      for (const r of [10, 12, 14]) {
        await tap(c, r);
        const st = await p.getAttribute(".bar.placing", "data-state");
        if (st === "ready") {
          spot = [c, r];
          break;
        }
        blockedMsg ||= await p.textContent(".bar.placing .msg");
      }
    }
    check("a free spot is found and shown as ready", !!spot, spot ? spot.join(",") : "none");
    check("a blocked spot explains why", blockedMsg === "" || blockedMsg.endsWith("."), blockedMsg);
    check("a tap alone builds nothing", (await sim("get_world")).buildings.length === 0);
    await p.screenshot({ path: `${out}/2-ghost.png` });
    await p.click(".bar.placing button[name=confirm]");
    await wait(800);
    let w = await sim("get_world");
    check("confirm builds it in the simulation", w.buildings.length === 1 && w.buildings[0].col === spot[0] && w.buildings[0].row === spot[1]);
    check("the renderer draws it", (await p.evaluate(() => window.__lw.stats().buildings)) === 1);
    {
      const st = await p.evaluate(() => window.__lw.stats());
      check("the new building is not hidden behind trees in the panel", st.buildingVisibility >= 0.6, `visible ${Math.round(st.buildingVisibility * 100)}%, ${st.seeThroughTrees} see-through trees`);
    }
    await p.screenshot({ path: `${out}/3-built.png` });
    {
      // The wallpaper page, opened after the building exists and fed by the same simulation.
      const wp = await browser.newPage({ viewport: { width: 1280, height: 720 } });
      wp.on("pageerror", (e) => errors.push("wallpaper: " + e.message));
      await wp.goto(`http://localhost:5173/wallpaper.html?sim=${SIM}`);
      await wp.waitForSelector("body[data-ready=true]", { timeout: 30000 });
      await wait(1500);
      let st = await wp.evaluate(() => window.__lw.stats());
      check("the wallpaper draws the building", st.buildings === 1);
      check("the building is not hidden behind trees on the wallpaper", st.buildingVisibility >= 0.6, `visible ${Math.round(st.buildingVisibility * 100)}%`);
      await wp.screenshot({ path: `${out}/3b-wallpaper-built.png` });
      // A building placed while the wallpaper is already open appears there too.
      let extra = null;
      for (let c = 4; c < 20 && !extra; c++) for (let r = 4; r < 20 && !extra; r++) {
        const res = await sim("place_building", { kind: "bench", col: c, row: r });
        if (res.ok) extra = [c, r];
      }
      await wait(2500);
      st = await wp.evaluate(() => window.__lw.stats());
      check("a building placed later shows up on the open wallpaper", !!extra && st.buildings === 2, `${st.buildings} buildings`);
      check("that one is not hidden either", st.buildingVisibility >= 0.6, `visible ${Math.round(st.buildingVisibility * 100)}%`);
      await wp.screenshot({ path: `${out}/3c-wallpaper-second.png` });
      await wp.close();
      if (extra) {
        const id = (await sim("get_world")).buildings.find((b) => b.col === extra[0] && b.row === extra[1])?.id;
        await sim("remove_building", { id });
        await wait(1500);
      }
    }

    await tap(spot[0], spot[1]);
    check("tapping a building opens the inspector", !!(await p.$(".bar.inspector")));
    await p.screenshot({ path: `${out}/4-inspector.png` });
    await p.click(".bar.inspector button[name=move]");
    let moved = null;
    const near = [];
    for (let d = 1; d <= 3; d++) for (let dc = -d; dc <= d; dc++) for (let dr = -d; dr <= d; dr++) if (Math.max(Math.abs(dc), Math.abs(dr)) === d) near.push([spot[0] + dc, spot[1] + dr]);
    for (const [c, r] of near) {
      await tap(c, r);
      if ((await p.getAttribute(".bar.placing", "data-state")) === "ready") {
        moved = [c, r];
        break;
      }
    }
    check("move finds a new spot", !!moved);
    if (moved) {
      await p.click(".bar.placing button[name=confirm]");
      await wait(800);
      w = await sim("get_world");
      check("move confirmed in the simulation", w.buildings[0]?.col === moved[0] && w.buildings[0]?.row === moved[1]);
      await tap(moved[0], moved[1]);
      await p.click(".bar.inspector button[name=remove]");
      await wait(800);
      w = await sim("get_world");
      check("remove takes it away", w.buildings.length === 0 && (await p.evaluate(() => window.__lw.stats().buildings)) === 0);
      check("remove says what came back", (await p.textContent(".toast")).includes("Half"));
    }

    await p.click("button.card.build[data-kind=bench]");
    await tap(12, 12);
    await p.keyboard.press("Escape");
    await p.keyboard.press("Escape");
    check("Escape cancels placement", (await p.$$(".bar.placing")).length === 0);
    check("cancel built nothing", (await sim("get_world")).buildings.length === 0);

    await p.click("nav.tabs button[data-tab=journal]");
    await wait(300);
    check("journal shows discoveries", (await p.$$(".discovery:not(.unknown)")).length > 0);
    check("only the journal page is visible", (await p.isHidden(".page[data-tab=build]")) && (await p.isVisible(".page[data-tab=journal]")));
    await p.screenshot({ path: `${out}/5-journal.png` });
    await p.click("nav.tabs button[data-tab=settings]");
    await wait(300);
    check("settings has the wallpaper controls", await p.isVisible("select[name=fps]"));
    await p.screenshot({ path: `${out}/6-settings.png` });
    check("no page errors", errors.length === 0, errors.join(" | "));
  } catch (e) {
    check("test ran to the end", false, String(e));
  } finally {
    await browser?.close();
    server.kill();
    vite.kill();
  }
  console.log(failures.length ? `${failures.length} failed` : "all passed");
  process.exit(failures.length ? 1 : 0);
})();
