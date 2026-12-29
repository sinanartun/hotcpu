// The hardware names on the leaderboard, split and keyed by the page's own code.
import { readFileSync } from "node:fs";

export const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const block = read("src/leaderboard.html").match(/\/\/ parts:start.*\r?\n([\s\S]*?)\/\/ parts:end/)[1];
export const { amazonQuery, hwParts, specKey } = new Function(`${block}; return { amazonQuery, hwParts, specKey };`)();

// file: a saved /api/benchmarks response. Without it, the live site is asked.
export async function leaderboardParts(file) {
  const data = file
    ? JSON.parse(readFileSync(file, "utf8"))
    : await fetch("https://hotcpu.github.rocks/api/benchmarks?limit=250").then((res) => res.json());
  if (!data.ok) throw new Error(data.error || "The leaderboard did not answer");
  const parts = new Map();
  const add = (field, name) => {
    const key = name && specKey(field, name);
    if (key) parts.set(`${field}:${key}`, { field, key, name });
  };
  for (const item of data.items) {
    add("cpu", item.cpuName);
    for (const [field, value] of Object.entries(item.hardware || {}))
      if (value) for (const part of hwParts(field, value).parts) add(field, part.name);
  }
  return [...parts.values()];
}
