// Lists the hardware on the leaderboard that has no entry in website/public/hardware-specs.json.
// Usage: node leaderboard-worker/missing-specs.mjs [saved /api/benchmarks response]
import { amazonQuery, leaderboardParts, read } from "./leaderboard-parts.mjs";

// Looked up before without finding published specs. Keys as in hardware-specs.json, with the field in front.
const NO_SPECS = new Set(["motherboard:nimo direct inc. portable computer"]);

const specs = JSON.parse(read("../website/public/hardware-specs.json"));
const parts = await leaderboardParts(process.argv[2]);
// Names without an Amazon link say nothing about the model, except processors.
const missing = parts.filter(({ field, key, name }) =>
  !specs[field]?.[key] && !NO_SPECS.has(`${field}:${key}`) && (field === "cpu" || amazonQuery(field, name)));
for (const { field, key, name } of missing) console.log(`${field}:${key}\t${name}`);
console.log(`${missing.length} without specs, ${parts.length} names checked`);
