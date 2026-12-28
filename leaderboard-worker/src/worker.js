import LEADERBOARD_HTML from "./leaderboard.html";

// The leaderboard ranks one benchmark kind. Scores of the retired 4-stage suite, which older
// HotCPU versions still upload, are on another scale. They are refused with an explanation, because
// a rank among scores nobody can see is misleading. Earlier ones stay in the unlisted "benchmarks" table.
const RANKED_KIND = "cpu-raytrace-mt-v5";
const RANKED_TABLE = "benchmarks_raytrace_v5";
const RETIRED_KIND_ERROR = "This score comes from an older HotCPU benchmark that is no longer ranked. Update HotCPU, run the benchmark again and publish the new score.";

// Hardware details a user may publish since HotCPU 1.13: field in the upload, column, longest text.
const HARDWARE_FIELDS = [
  ["motherboard", "motherboard", 120],
  ["memory", "memory_modules", 200],
  ["disks", "disks", 400],
  ["gpu", "gpu", 200],
  ["monitors", "monitors", 300],
  ["mouse", "mouse", 160],
  ["keyboard", "keyboard", 160],
];
const HARDWARE_COLUMNS = HARDWARE_FIELDS.map(([, column]) => column);

const LIST_COLUMNS = `display_name, score, best_score, score_unit, baseline_device, cpu_name, physical_cores, logical_processors, total_memory_mb, duration_secs, samples, peak_temp_c, peak_power_w, app_version, run_count, updated_at, ${HARDWARE_COLUMNS.join(", ")}`;

// How the benchmark makes a score, see benchmark/src/result.rs and renderer.rs: it traces whole rows of
// 800 pixels with 10 samples each for 30 seconds, and the score is the samples divided by the baseline.
const BASELINE_SAMPLES = 5062500;
const SAMPLES_PER_ROW = 8000;
const MIN_DURATION_SECS = 29.9;
// Far above any real processor: the fastest one so far makes about 12 per core.
const MAX_SCORE_PER_CORE = 40;
const IMPLAUSIBLE_ERROR = "This score does not match the benchmark run, so it was not published. Run the benchmark again and publish the new score.";

const TODAY_LIMIT = 10;

// Error reports: only new kinds of errors need a row, so this is far more than HotCPU should ever cause.
const MAX_ERROR_ROWS = 5000;
// The privacy page promises this.
const ERROR_RETENTION_DAYS = 180;

const MAX_BODY_BYTES = 16384;
const CORS_HEADERS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
  "Access-Control-Allow-Headers": "Content-Type",
};
function jsonResponse(payload, status = 200) {
  return new Response(JSON.stringify(payload), {
    status,
    headers: { "Content-Type": "application/json; charset=utf-8", "Cache-Control": "no-store", ...CORS_HEADERS },
  });
}
function sanitizeText(val, maxLen) {
  if (typeof val !== "string") return "";
  return val.replace(/[\u0000-\u001F\u007F]/g, "").trim().slice(0, maxLen);
}
// Missing, for example from an older HotCPU or because the user keeps it private: all blank.
function readHardware(value) {
  const given = value && typeof value === "object" && !Array.isArray(value) ? value : {};
  return HARDWARE_FIELDS.map(([field, , maxLen]) => sanitizeText(sanitizeText(given[field], 1000).replace(/[\p{C}\p{Zl}\p{Zp}]/gu, ""), maxLen));
}
function sanitizeMachineId(val) {
  const clean = sanitizeText(val, 128).toLowerCase();
  return /^[a-z0-9_-]{8,128}$/.test(clean) ? clean : "";
}
// Turns away made-up scores that contradict their own run. It cannot stop someone who fakes a whole run.
function isPlausibleRun({ score, samples, durationSecs, physicalCores, logicalProcessors }) {
  const cores = Math.max(1, physicalCores || logicalProcessors);
  return Number.isInteger(samples) && samples > 0 && samples % SAMPLES_PER_ROW === 0
    && Math.abs(score - samples / BASELINE_SAMPLES) <= 0.006 // HotCPU 1.0.12 rounds to two decimals
    && durationSecs >= MIN_DURATION_SECS
    && score <= cores * MAX_SCORE_PER_CORE;
}
async function computeRank(db, table, bestScore) {
  const row = await db.prepare(`SELECT COUNT(*) AS higher FROM ${table} WHERE best_score > ?`).bind(bestScore).first();
  return Number(row?.higher ?? 0) + 1;
}
async function handleGetMachine(db, rawId) {
  const machineId = sanitizeMachineId(rawId);
  if (!machineId) return jsonResponse({ ok: false, error: "Invalid machineId" }, 400);
  const row = await db.prepare(`SELECT display_name, score, best_score, cpu_name, run_count, updated_at FROM ${RANKED_TABLE} WHERE machine_id = ?`).bind(machineId).first();
  if (!row) return jsonResponse({ ok: true, registered: false });
  const rank = await computeRank(db, RANKED_TABLE, row.best_score);
  return jsonResponse({ ok: true, registered: true, displayName: row.display_name, lastScore: row.score, bestScore: row.best_score, cpuName: row.cpu_name, runCount: row.run_count, rank, updatedAt: row.updated_at });
}
// Both leaderboards expose the same published fields, never the machine ID.
function systemDetails(r) {
  return {
    physicalCores: r.physical_cores, logicalProcessors: r.logical_processors,
    totalMemoryMb: r.total_memory_mb, peakTempC: r.peak_temp_c, peakPowerW: r.peak_power_w,
    appVersion: r.app_version, runCount: r.run_count, updatedAt: r.updated_at,
    hardware: Object.fromEntries(HARDWARE_FIELDS.map(([field, column]) => [field, r[column]])),
  };
}

// The best scores of the current day. A day starts at midnight UTC, so it is the same for every visitor.
async function listToday(db) {
  const day = new Date().toISOString().slice(0, 10);
  const res = await db.prepare(`SELECT ${LIST_COLUMNS}, day_best_score FROM ${RANKED_TABLE} WHERE updated_at >= ? AND day_best_score > 0 ORDER BY day_best_score DESC, updated_at LIMIT ${TODAY_LIMIT}`).bind(day).all();
  const rows = res.results || [];
  return { startsAt: `${day}T00:00:00.000Z`, items: rows.map((r) => ({ rank: rows.findIndex((other) => other.day_best_score === r.day_best_score) + 1, displayName: r.display_name, cpuName: r.cpu_name, score: r.day_best_score, ...systemDetails(r) })) };
}
async function handleListBenchmarks(db, url) {
  const limitParam = Number(url.searchParams.get("limit") || 100);
  const limit = Number.isFinite(limitParam) ? Math.min(Math.max(Math.trunc(limitParam), 1), 250) : 100;
  const q = sanitizeText(url.searchParams.get("q") || "", 80);
  const searched = ["display_name", "cpu_name", ...HARDWARE_COLUMNS];
  const where = q ? `WHERE ${searched.map((column) => `${column} LIKE ?`).join(" OR ")}` : "";
  const res = await db.prepare(`SELECT ${LIST_COLUMNS}, (SELECT COUNT(*) FROM ${RANKED_TABLE} AS other WHERE other.best_score > ${RANKED_TABLE}.best_score) + 1 AS rank FROM ${RANKED_TABLE} ${where} ORDER BY best_score DESC, updated_at DESC LIMIT ?`)
    .bind(...(q ? searched.map(() => "%" + q + "%") : []), limit).all();
  const rows = res.results || [];
  const statsRow = await db.prepare(`SELECT COUNT(*) AS total_machines, COALESCE(SUM(run_count), 0) AS total_runs, COALESCE(MAX(best_score), 0) AS top_score, COALESCE(AVG(best_score), 0) AS avg_score FROM ${RANKED_TABLE}`).first();
  const items = rows.map((r) => ({ rank: r.rank, displayName: r.display_name, score: r.score, bestScore: r.best_score, scoreUnit: "kApollo", baselineDevice: "Apollo Moon Computer", cpuName: r.cpu_name, durationSecs: r.duration_secs, samples: r.samples, ...systemDetails(r) }));
  return jsonResponse({ ok: true, stats: { totalMachines: Number(statsRow?.total_machines ?? 0), totalRuns: Number(statsRow?.total_runs ?? 0), topScore: Number(statsRow?.top_score ?? 0), avgScore: Number(statsRow?.avg_score ?? 0) }, today: await listToday(db), items });
}
async function handleSubmitBenchmark(request, env) {
  const db = env.DB;
  const { success } = await env.SUBMIT_LIMITER.limit({ key: request.headers.get("cf-connecting-ip") || "unknown" });
  if (!success) return jsonResponse({ ok: false, error: "Too many scores in a short time. Wait a minute and publish again." }, 429);
  const contentLength = Number(request.headers.get("content-length") || 0);
  if (contentLength > MAX_BODY_BYTES) return jsonResponse({ ok: false, error: "Payload too large" }, 413);
  const rawText = await request.text();
  if (rawText.length > MAX_BODY_BYTES) return jsonResponse({ ok: false, error: "Payload too large" }, 413);
  let body;
  try { body = JSON.parse(rawText); } catch { return jsonResponse({ ok: false, error: "Invalid JSON payload" }, 400); }
  const machineId = sanitizeMachineId(body.machineId || body.machineIdHash || "");
  if (!machineId) return jsonResponse({ ok: false, error: "Valid machineId is required" }, 400);
  const score = Number(body.score);
  if (!Number.isFinite(score) || score <= 0 || score > 100000) return jsonResponse({ ok: false, error: "Invalid benchmark score" }, 400);
  const cpuName = sanitizeText(body.cpuName || "", 120);
  if (!cpuName) return jsonResponse({ ok: false, error: "cpuName is required" }, 400);
  const incomingName = sanitizeText(body.displayName || "", 40);
  const cpuVendor = sanitizeText(body.cpuVendor || "", 40);
  const scoreUnit = "kApollo";
  const baselineDevice = "Apollo Moon Computer";
  const appVersion = sanitizeText(body.appVersion || "", 32);
  const benchmarkKind = sanitizeText(body.benchmarkKind || "cpu-unified-v4", 48) || "cpu-unified-v4";
  if (benchmarkKind !== RANKED_KIND) return jsonResponse({ ok: false, error: RETIRED_KIND_ERROR }, 409);
  const physicalCores = Math.max(0, Math.min(512, Math.trunc(Number(body.physicalCores) || 0)));
  const logicalProcessors = Math.max(0, Math.min(1024, Math.trunc(Number(body.logicalProcessors) || 0)));
  const totalMemoryMb = Math.max(0, Math.min(16777216, Math.trunc(Number(body.totalMemoryMb) || 0)));
  const durationSecs = Number.isFinite(Number(body.durationSecs)) ? Math.max(1, Math.min(120, Number(body.durationSecs))) : 20.0;
  const samples = Math.max(0, Math.trunc(Number(body.samples) || 0));
  if (!isPlausibleRun({ score, samples: Number(body.samples), durationSecs: Number(body.durationSecs), physicalCores, logicalProcessors })) {
    console.log(JSON.stringify({ event: "benchmark_rejected", cpuName, score, samples, durationSecs: body.durationSecs, physicalCores, logicalProcessors }));
    return jsonResponse({ ok: false, error: IMPLAUSIBLE_ERROR }, 422);
  }
  const peakTempRaw = body.peakTempC != null ? Number(body.peakTempC) : null;
  const peakTempC = peakTempRaw != null && Number.isFinite(peakTempRaw) && peakTempRaw > 0 && peakTempRaw < 150 ? Math.round(peakTempRaw * 10) / 10 : null;
  const peakPowerRaw = body.peakPowerW != null ? Number(body.peakPowerW) : null;
  const peakPowerW = peakPowerRaw != null && Number.isFinite(peakPowerRaw) && peakPowerRaw > 0 && peakPowerRaw < 2000 ? Math.round(peakPowerRaw * 10) / 10 : null;
  // Always replaced as a whole, so publishing without the details removes earlier ones.
  const hardware = readHardware(body.hardware);
  const table = RANKED_TABLE;
  const now = new Date().toISOString();
  const existing = await db.prepare(`SELECT display_name, best_score, run_count FROM ${table} WHERE machine_id = ?`).bind(machineId).first();
  if (!existing) {
    if (!incomingName) return jsonResponse({ ok: false, needsDisplayName: true, error: "Display name is required for first-time submission." }, 428);
    await db.prepare(`INSERT INTO ${table} (machine_id, display_name, score, best_score, day_best_score, score_unit, baseline_device, cpu_name, cpu_vendor, physical_cores, logical_processors, total_memory_mb, duration_secs, samples, peak_temp_c, peak_power_w, app_version, benchmark_kind, run_count, created_at, updated_at, ${HARDWARE_COLUMNS.join(", ")}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?${", ?".repeat(HARDWARE_COLUMNS.length)})`).bind(machineId, incomingName, score, score, score, scoreUnit, baselineDevice, cpuName, cpuVendor, physicalCores, logicalProcessors, totalMemoryMb, durationSecs, samples, peakTempC, peakPowerW, appVersion, benchmarkKind, now, now, ...hardware).run();
    const rank = await computeRank(db, table, score);
    console.log(JSON.stringify({ event: "benchmark_created", cpuName, score, rank }));
    return jsonResponse({ ok: true, updated: false, displayName: incomingName, score, bestScore: score, runCount: 1, rank, leaderboardUrl: "https://hotcpu.github.rocks/leaderboard" }, 201);
  }
  const finalName = incomingName || existing.display_name;
  const newBest = Math.max(Number(existing.best_score || 0), score);
  const newRunCount = Number(existing.run_count || 1) + 1;
  // updated_at still holds the time of the previous score here.
  await db.prepare(`UPDATE ${table} SET display_name = ?, score = ?, best_score = ?, day_best_score = CASE WHEN updated_at >= ? THEN MAX(day_best_score, ?) ELSE ? END, score_unit = ?, baseline_device = ?, cpu_name = ?, cpu_vendor = ?, physical_cores = ?, logical_processors = ?, total_memory_mb = ?, duration_secs = ?, samples = ?, peak_temp_c = COALESCE(?, peak_temp_c), peak_power_w = COALESCE(?, peak_power_w), app_version = ?, benchmark_kind = ?, run_count = ?, updated_at = ?${HARDWARE_COLUMNS.map((column) => `, ${column} = ?`).join("")} WHERE machine_id = ?`).bind(finalName, score, newBest, now.slice(0, 10), score, score, scoreUnit, baselineDevice, cpuName, cpuVendor, physicalCores, logicalProcessors, totalMemoryMb, durationSecs, samples, peakTempC, peakPowerW, appVersion, benchmarkKind, newRunCount, now, ...hardware, machineId).run();
  const rank = await computeRank(db, table, newBest);
  console.log(JSON.stringify({ event: "benchmark_updated", cpuName, score, bestScore: newBest, rank }));
  return jsonResponse({ ok: true, updated: true, displayName: finalName, score, bestScore: newBest, runCount: newRunCount, rank, leaderboardUrl: "https://hotcpu.github.rocks/leaderboard" });
}
// Text with line breaks. Everything else that cannot be seen is taken out.
function sanitizeLines(val, maxLen) {
  if (typeof val !== "string") return "";
  return val.replace(/\r\n?/g, "\n").replace(/[\u0000-\u0009\u000B-\u001F\u007F]/g, "").trim().slice(0, maxLen);
}
// Errors from users who allowed it, see ErrorReporter.cs. The privacy page lists what is kept: nothing
// about the sender, so do not add the IP address here or to the log.
async function handleErrorReport(request, env) {
  const { success } = await env.REPORT_LIMITER.limit({ key: request.headers.get("cf-connecting-ip") || "unknown" });
  if (!success) return jsonResponse({ ok: false, error: "Too many reports" }, 429);
  if (Number(request.headers.get("content-length") || 0) > MAX_BODY_BYTES) return jsonResponse({ ok: false, error: "Payload too large" }, 413);
  const rawText = await request.text();
  if (rawText.length > MAX_BODY_BYTES) return jsonResponse({ ok: false, error: "Payload too large" }, 413);
  let body;
  try { body = JSON.parse(rawText); } catch { return jsonResponse({ ok: false, error: "Invalid JSON payload" }, 400); }
  const appVersion = sanitizeText(body?.appVersion, 32);
  const area = sanitizeText(body?.area, 40);
  const context = sanitizeText(body?.context, 300);
  const errorType = sanitizeText(body?.errorType, 300);
  const message = sanitizeLines(body?.message, 1500);
  const stack = sanitizeLines(body?.stack, 6000);
  if (!/^\d+(\.\d+){1,3}$/.test(appVersion) || !area || !/^[A-Za-z_]/.test(errorType)) return jsonResponse({ ok: false, error: "Invalid report" }, 400);
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode([appVersion, area, errorType, stack || context].join("\n")));
  const id = [...new Uint8Array(digest)].slice(0, 16).map((x) => x.toString(16).padStart(2, "0")).join("");
  const now = new Date();
  const oldest = new Date(now.getTime() - ERROR_RETENTION_DAYS * 86400000).toISOString();
  await env.DB.prepare("DELETE FROM error_reports WHERE last_seen < ?").bind(oldest).run();
  const windowsVersion = sanitizeText(body.windowsVersion, 32);
  const runtimeVersion = sanitizeText(body.runtimeVersion, 32);
  const updated = await env.DB.prepare("UPDATE error_reports SET report_count = report_count + 1, last_seen = ?, context = ?, message = ?, windows_version = ?, runtime_version = ? WHERE id = ?")
    .bind(now.toISOString(), context, message, windowsVersion, runtimeVersion, id).run();
  if (!updated.meta.changes) {
    const row = await env.DB.prepare("SELECT COUNT(*) AS total FROM error_reports").first();
    if (Number(row?.total ?? 0) >= MAX_ERROR_ROWS) return jsonResponse({ ok: false, error: "No room for new reports" }, 503);
    // Two first reports of the same error can arrive together.
    await env.DB.prepare("INSERT INTO error_reports (id, app_version, area, context, error_type, message, stack, windows_version, runtime_version, report_count, first_seen, last_seen) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?) ON CONFLICT(id) DO UPDATE SET report_count = report_count + 1, last_seen = excluded.last_seen")
      .bind(id, appVersion, area, context, errorType, message, stack, windowsVersion, runtimeVersion, now.toISOString(), now.toISOString()).run();
  }
  return jsonResponse({ ok: true }, 201);
}
export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const path = url.pathname;
    if (request.method === "OPTIONS") return new Response(null, { status: 204, headers: CORS_HEADERS });
    try {
      if (path === "/" || path === "/index.html" || path === "/leaderboard" || path === "/leaderboard/") {
        return new Response(LEADERBOARD_HTML, { headers: { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "public, max-age=60" } });
      }
      if (path === "/api/benchmarks" && request.method === "GET") return await handleListBenchmarks(env.DB, url);
      if (path === "/api/benchmarks" && request.method === "POST") return await handleSubmitBenchmark(request, env);
      if (path === "/api/errors" && request.method === "POST") return await handleErrorReport(request, env);
      if (path.startsWith("/api/machines/") && request.method === "GET") return await handleGetMachine(env.DB, decodeURIComponent(path.slice("/api/machines/".length)));
      return jsonResponse({ ok: false, error: "Not found" }, 404);
    } catch (err) {
      console.error(JSON.stringify({ event: "worker_error", path, message: String(err?.message || err) }));
      return jsonResponse({ ok: false, error: "Internal server error" }, 500);
    }
  },
};
