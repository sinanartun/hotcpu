import assert from "node:assert/strict";
import test from "node:test";
import { read } from "./leaderboard-parts.mjs";

// Run the actual inline renderer with local catalogues and a minimal DOM.
async function renderer(offline = false) {
  const script = read("src/leaderboard.html").split("<script>")[1].split("</script>")[0];
  const element = { addEventListener() {}, setAttribute() {}, getAttribute() { return "false"; } };
  const document = { ...element, createElement: () => ({ ...element }), getElementById: () => element };
  const fetch = async path => {
    if (offline) throw Error("offline");
    return { ok: true, json: () => JSON.parse(read("../website/public" + path)) };
  };
  const run = new Function("document", "fetch", "addEventListener", "setInterval",
    script.slice(0, script.lastIndexOf("load();")) + "\nreturn specsReady.then(() => row)");
  return run(document, fetch, () => {}, () => {});
}

const item = { rank: 1, displayName: "Example", cpuName: "AMD Ryzen AI 7 350 w/ Radeon 860M",
  physicalCores: 8, logicalProcessors: 16, bestScore: 50, score: 50 };

test("exact matches keep catalogue cards, similar model names get reported data", async () => {
  const render = await renderer();
  const html = render({ ...item, hardware: { gpu: "AMD Radeon(TM) 860M Graphics" } }, 0, 50);
  assert.match(html, /data-spec="cpu:amd ryzen ai 7 350"/);
  assert.match(html, /data-spec="gpu:amd radeon 860m graphics"/);
  assert.doesNotMatch(html, /data-reported/);
  assert.match(render({ ...item, cpuName: "AMD Ryzen AI 7 350X" }, 0, 50), /data-reported/);
});

test("missing catalogues keep per-system measurements separate and escape reported values", async () => {
  const render = await renderer(true);
  const model = 'Test "<model> & Co';
  const row = cores => render({ ...item, cpuName: model, physicalCores: cores,
    hardware: { motherboard: "HP 8DF4" } }, 0, 50);
  assert.match(row(4), /&quot;Cores&quot;,4/);
  assert.match(row(8), /&quot;Cores&quot;,8/);
  assert.doesNotMatch(row(8), /<model>|&quot;Cores&quot;,4/);
  assert.match(row(8), /&lt;model&gt; &amp; Co/);
});

test("reported sizes and display modes stay with their parts, unnamed parts have no shopping link", async () => {
  const render = await renderer();
  const html = render({ ...item, hardware: { monitors: "1920×1200 60 Hz",
    disks: "Test SSD (1 TB)", memory: "24 GB LPDDR5-7500 · 4 × 6 GB Hynix TEST1234" } }, 0, 50);
  assert.match(html, /&quot;Capacity&quot;,&quot;1 TB/);
  assert.match(html, /&quot;Modules&quot;,&quot;4 × 6 GB/);
  assert.match(html, /&quot;Display mode&quot;,&quot;1920×1200 60 Hz/);
  assert.match(html, /amazon.com\/s\?k=Test%20SSD/);
  assert.doesNotMatch(html, /amazon.com\/s\?k=1920/);
  const sparse = render({ ...item, totalMemoryMb: 8192 }, 0, 50);
  assert.match(sparse, /8.0 GB usable/);
  assert.equal(sparse.match(/Not provided/g).length, 6);
  assert.doesNotMatch(sparse, /amazon\.com/);
});
