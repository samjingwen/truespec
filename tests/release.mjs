import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createReleaseManifest } from "../scripts/release-manifest.mjs";
import {
  createReleasePlan,
  packageVersion,
  releaseTargets,
} from "../scripts/release-plan.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

function occurrences(value, pattern) {
  return [...value.matchAll(pattern)].length;
}

function sha256(value) {
  return createHash("sha256").update(value).digest("hex");
}

const plan = createReleasePlan();
assert.equal(packageVersion(), "0.1.1");
assert.equal(plan.tag, "v0.1.1");
assert.equal(plan.version, "0.1.1");
assert.deepEqual(
  releaseTargets.map(({ target }) => target),
  [
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "aarch64-unknown-linux-gnu",
    "x86_64-unknown-linux-gnu",
  ],
);
const targetDefinitions = JSON.parse(
  fs.readFileSync(path.join(root, "release-targets.json"), "utf8"),
);
assert.deepEqual(
  releaseTargets,
  targetDefinitions.map(({ target, runner, platform }) => ({ target, runner, platform })),
);
assert.match(
  fs.readFileSync(path.join(root, "src/update.rs"), "utf8"),
  /include_str!\("\.\.\/release-targets\.json"\)/,
);
assert.throws(() => createReleasePlan("v0.1.0"), /does not match Cargo package version/);

const workflow = fs.readFileSync(path.join(root, ".github/workflows/release.yml"), "utf8");
assert.match(workflow, /^  pull_request:\s*$/m);
assert.match(workflow, /^  contents: read\s*$/m);
assert.equal(occurrences(workflow, /^\s+contents: write\s*$/gm), 1);
assert.equal(occurrences(workflow, /^\s+id-token: write\s*$/gm), 1);
assert.equal(occurrences(workflow, /^\s+attestations: write\s*$/gm), 1);
assert.equal(occurrences(workflow, /GH_TOKEN:/g), 1);
assert.doesNotMatch(workflow, /cargo-dist|axodotdev|windows-/i);
assert.doesNotMatch(workflow, /\bcurl\b/);
assert.match(workflow, /rustup toolchain install 1\.95\.0/);
assert.equal(occurrences(workflow, /if: github\.event_name == 'push'/g), 3);
assert.match(workflow, /git merge-base --is-ancestor "\$release_commit" origin\/master/);
assert.match(workflow, /fetch-depth: 0/);
const actionReferences = [
  ...workflow.matchAll(/^\s*uses:\s*([^\s]+)(?:\s+#.*)?$/gm),
];
assert.ok(actionReferences.length > 0);
for (const action of actionReferences) {
  assert.match(action[1], /^actions\//, `action is not first-party: ${action[1]}`);
  assert.match(action[1], /^[^@]+@[0-9a-f]{40}$/, `action is not commit-pinned: ${action[1]}`);
}

for (const script of ["install.sh", "scripts/package-release.sh"]) {
  const syntax = spawnSync("sh", ["-n", path.join(root, script)], {
    encoding: "utf8",
  });
  assert.equal(syntax.status, 0, `${script}\n${syntax.stderr}`);
}

const cargoManifest = fs.readFileSync(path.join(root, "Cargo.toml"), "utf8");
assert.match(
  cargoManifest,
  /\[profile\.release\][\s\S]*?codegen-units = 1[\s\S]*?lto = "thin"/,
);
assert.match(cargoManifest, /\[profile\.dist\]\s+inherits = "release"/);

const fixture = fs.mkdtempSync(path.join(os.tmpdir(), "truespec-release-"));
try {
  fs.copyFileSync(path.join(root, "install.sh"), path.join(fixture, "install.sh"));
  for (const { target } of releaseTargets) {
    const archiveName = `truespec-${target}.tar.gz`;
    const contents = Buffer.from(`fixture archive for ${target}\n`);
    fs.writeFileSync(path.join(fixture, archiveName), contents);
    fs.writeFileSync(
      path.join(fixture, `${archiveName}.sha256`),
      `${sha256(contents)}  ${archiveName}\n`,
    );
  }

  const manifest = createReleaseManifest({
    directory: fixture,
    tag: "v0.1.1",
    commit: "a".repeat(40),
  });
  assert.equal(manifest.schema_version, 1);
  assert.equal(manifest.artifacts.length, 5);
  assert.equal(manifest.release.commit, "a".repeat(40));
  assert.equal(
    fs.readFileSync(path.join(fixture, "sha256.sum"), "utf8").trim().split("\n").length,
    10,
  );
  assert.match(
    fs.readFileSync(path.join(fixture, "release-notes.md"), "utf8"),
    /releases\/latest\/download\/install\.sh/,
  );

  const corruptedTarget = releaseTargets[0].target;
  const corruptedArchive = fs.readFileSync(
    path.join(fixture, `truespec-${corruptedTarget}.tar.gz`),
  );
  fs.writeFileSync(
    path.join(fixture, `truespec-${corruptedTarget}.tar.gz.sha256`),
    `${sha256(corruptedArchive)}  wrong-name.tar.gz\n`,
  );
  assert.throws(
    () =>
      createReleaseManifest({
        directory: fixture,
        tag: "v0.1.1",
        commit: "a".repeat(40),
      }),
    /sidecar names wrong-name\.tar\.gz/,
  );
  fs.writeFileSync(
    path.join(fixture, `truespec-${corruptedTarget}.tar.gz.sha256`),
    `${"0".repeat(64)}  truespec-${corruptedTarget}.tar.gz\n`,
  );
  assert.throws(
    () =>
      createReleaseManifest({
        directory: fixture,
        tag: "v0.1.1",
        commit: "a".repeat(40),
      }),
    /checksum mismatch/,
  );
} finally {
  fs.rmSync(fixture, { recursive: true, force: true });
}

console.log("Verified release plan, workflow permissions, pinned actions, and manifest integrity.");
