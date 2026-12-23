-- Hardware details published since HotCPU 1.0.13.0. Existing entries keep them blank.
-- Run once, before deploying the worker that uses these columns:
--   npx wrangler d1 execute hotcpu-benchmarks --remote --file migrations/0001_hardware_details.sql
ALTER TABLE benchmarks_raytrace_v5 ADD COLUMN motherboard TEXT NOT NULL DEFAULT '';
ALTER TABLE benchmarks_raytrace_v5 ADD COLUMN memory_modules TEXT NOT NULL DEFAULT '';
ALTER TABLE benchmarks_raytrace_v5 ADD COLUMN disks TEXT NOT NULL DEFAULT '';
ALTER TABLE benchmarks_raytrace_v5 ADD COLUMN gpu TEXT NOT NULL DEFAULT '';
ALTER TABLE benchmarks_raytrace_v5 ADD COLUMN monitors TEXT NOT NULL DEFAULT '';
ALTER TABLE benchmarks_raytrace_v5 ADD COLUMN mouse TEXT NOT NULL DEFAULT '';
ALTER TABLE benchmarks_raytrace_v5 ADD COLUMN keyboard TEXT NOT NULL DEFAULT '';
