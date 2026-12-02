import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const installer = path.join(root, "install.sh");
const fixture = fs.mkdtempSync(path.join(os.tmpdir(), "truespec-installer-"));

function run(command, args, options = {}) {
  const result = spawnSync(command, args, {
    cwd: root,
    encoding: "utf8",
    ...options,
  });
  return result;
}

function requireSuccess(result, label) {
  assert.equal(
    result.status,
    0,
    `${label}\nstdout:\n${result.stdout}\nstderr:\n${result.stderr}`,
  );
}

function hostTarget() {
  const architecture =
    process.arch === "arm64"
      ? "aarch64"
      : process.arch === "x64"
        ? "x86_64"
        : null;
  assert.ok(architecture, `unsupported test architecture: ${process.arch}`);
  if (process.platform === "darwin") {
    return `${architecture}-apple-darwin`;
  }
  if (process.platform === "linux") {
    return `${architecture}-unknown-linux-gnu`;
  }
  assert.fail(`unsupported test platform: ${process.platform}`);
}

try {
  requireSuccess(run("sh", ["-n", installer]), "installer syntax check");

  const target = hostTarget();
  const assets = path.join(fixture, "assets");
  const packageRoot = path.join(fixture, `truespec-${target}`);
  const archiveName = `truespec-${target}.tar.gz`;
  const archive = path.join(assets, archiveName);
  const home = path.join(fixture, "home");
  const installDir = path.join(home, ".local", "bin");
  fs.mkdirSync(assets, { recursive: true });
  fs.mkdirSync(packageRoot, { recursive: true });

  const fixtureBinary = path.join(packageRoot, "truespec");
  fs.writeFileSync(fixtureBinary, '#!/bin/sh\nprintf "truespec 0.1.2\\n"\n', {
    mode: 0o755,
  });
  requireSuccess(
    run("tar", [
      "-czf",
      archive,
      "-C",
      path.dirname(packageRoot),
      path.basename(packageRoot),
    ]),
    "fixture archive build",
  );
  const digest = createHash("sha256").update(fs.readFileSync(archive)).digest("hex");
  fs.writeFileSync(path.join(assets, `${archiveName}.sha256`), `${digest} *${archiveName}\n`);

  const baseEnvironment = {
    ...process.env,
    HOME: home,
    TRUESPEC_DOWNLOAD_BASE: pathToFileURL(`${assets}${path.sep}`).href,
    TRUESPEC_INSTALL_DIR: installDir,
    TRUESPEC_TEST_ALLOW_FILE: "1",
    TRUESPEC_VERSION: "v0.1.2",
  };
  const installed = run("sh", [installer], { env: baseEnvironment });
  requireSuccess(installed, "fixture installation");
  assert.match(installed.stdout, /Installed truespec 0\.1\.2/);
  const installedBinary = path.join(installDir, "truespec");
  requireSuccess(run(installedBinary, ["--version"]), "installed fixture binary");
  assert.equal(run(installedBinary, ["--version"]).stdout.trim(), "truespec 0.1.2");

  fs.writeFileSync(installedBinary, '#!/bin/sh\nprintf "truespec 0.0.9\\n"\n', {
    mode: 0o755,
  });
  fs.appendFileSync(archive, "corrupt");
  const corrupted = run("sh", [installer], { env: baseEnvironment });
  assert.notEqual(corrupted.status, 0);
  assert.match(corrupted.stderr, /checksum verification failed/);
  assert.equal(run(installedBinary, ["--version"]).stdout.trim(), "truespec 0.0.9");

  const fakeBin = path.join(fixture, "fake-bin");
  const unsupportedHome = path.join(fixture, "unsupported-home");
  fs.mkdirSync(fakeBin);
  fs.writeFileSync(
    path.join(fakeBin, "uname"),
    '#!/bin/sh\nif [ "${1:-}" = "-s" ]; then printf "Haiku\\n"; else printf "x86_64\\n"; fi\n',
    { mode: 0o755 },
  );
  const unsupported = run("sh", [installer], {
    env: {
      ...baseEnvironment,
      HOME: unsupportedHome,
      PATH: `${fakeBin}${path.delimiter}${process.env.PATH}`,
      TRUESPEC_INSTALL_DIR: path.join(unsupportedHome, ".local", "bin"),
    },
  });
  assert.notEqual(unsupported.status, 0);
  assert.match(unsupported.stderr, /unsupported operating system: Haiku/);
  assert.ok(!fs.existsSync(path.join(unsupportedHome, ".local", "bin", "truespec")));

  console.log(
    `Verified install.sh for ${target}, checksum failure preservation, and unsupported hosts.`,
  );
} finally {
  fs.rmSync(fixture, { recursive: true, force: true });
}
