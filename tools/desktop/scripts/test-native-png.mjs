import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const target = resolve(root, process.env.CARGO_TARGET_DIR || "target");
const executable = resolve(target, "debug/examples", `png_capture_check${process.platform === "win32" ? ".exe" : ""}`);
const output = resolve(target, "native-png-check");
rmSync(output, { recursive: true, force: true });
mkdirSync(output, { recursive: true });
const started = Date.now();
const details = { platform: process.platform, arch: process.arch, node: process.version, executable };
writeFileSync(resolve(output, "process.json"), JSON.stringify(details, null, 2));
console.error(`Native PNG check: launching ${executable}`);
const result = spawnSync(executable, [output], {
  cwd: root,
  stdio: "inherit",
  timeout: 180_000,
  env: { ...process.env, RUST_BACKTRACE: "1", ZONKS_DESKTOP_SESSION_FILE: resolve(output, "unused-session.json") },
});
Object.assign(details, {
  elapsedMs: Date.now() - started,
  status: result.status,
  // Windows loader/crash codes are otherwise truncated to 8 bits by bash.
  statusHex: result.status === null ? null : `0x${(result.status >>> 0).toString(16)}`,
  signal: result.signal,
  error: result.error?.message,
});
writeFileSync(resolve(output, "process.json"), JSON.stringify(details, null, 2));
if (result.error || result.status !== 0) {
  const report = `Native PNG process failed: ${JSON.stringify(details)}`;
  console.error(report);
  if (!existsSync(resolve(output, "result.txt"))) writeFileSync(resolve(output, "result.txt"), report);
  process.exit(1);
}
