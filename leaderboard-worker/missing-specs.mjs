// Lists the hardware on the leaderboard that opens no spec card: it is neither in
// website/public/hardware-specs.json nor in the OpenDB file. Add it to the first one.
// Usage: node leaderboard-worker/missing-specs.mjs [saved /api/benchmarks response]
import { amazonQuery, leaderboardParts, read } from "./leaderboard-parts.mjs";

// Looked up before without finding published specs, or the name fits several models. Keys as in hardware-specs.json, with the field in front.
const NO_SPECS = new Set([
  "motherboard:nimo direct inc. portable computer",
  "motherboard:arl macan_arx",
  "motherboard:asus fa607nuq",
  "motherboard:casper bilgisayar sistemleri nlze 001",
  "memory:16gb3200mhz",
  "memory:9905789-068.a00g",
  "memory:rm4d8g4881t-hrrrwe1",
  "gpu:intel graphics",
  "monitors:b160qan03.y",
  "monitors:lg hdr wfhd",
  "monitors:mng007qx2-1",
  "keyboard:ite tech. inc. ite device(8176)",
  "keyboard:liteon dell wireless device",
]);

const specs = JSON.parse(read("../website/public/hardware-specs.json"));
let opendb = {};
try { opendb = JSON.parse(read("../website/public/hardware-specs-opendb.json")).parts; } catch { /* The page works without it too. */ }
const parts = await leaderboardParts(process.argv[2]);
// Names without an Amazon link say nothing about the model, except processors.
const missing = parts.filter(({ field, key, name }) =>
  !specs[field]?.[key] && !opendb[field]?.[key] && !NO_SPECS.has(`${field}:${key}`) && (field === "cpu" || amazonQuery(field, name)));
for (const { field, key, name } of missing) console.log(`${field}:${key}\t${name}`);
console.log(`${missing.length} without specs, ${parts.length} names checked`);
