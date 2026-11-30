import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

export const releaseTargets = Object.freeze([
  Object.freeze({
    target: "aarch64-apple-darwin",
    runner: "macos-15",
    platform: "Apple Silicon macOS",
  }),
  Object.freeze({
    target: "x86_64-apple-darwin",
    runner: "macos-15-intel",
    platform: "Intel macOS",
  }),
  Object.freeze({
    target: "aarch64-unknown-linux-gnu",
    runner: "ubuntu-22.04-arm",
    platform: "ARM64 GNU/Linux",
  }),
  Object.freeze({
    target: "x86_64-unknown-linux-gnu",
    runner: "ubuntu-22.04",
    platform: "x64 GNU/Linux",
  }),
]);

export function packageVersion(cargoToml = path.join(root, "Cargo.toml")) {
  const manifest = fs.readFileSync(cargoToml, "utf8");
  const packageHeader = /^\[package\]\s*$/m.exec(manifest);
  if (!packageHeader) {
    throw new Error("Cargo.toml has no [package] section");
  }
  const remainder = manifest.slice(packageHeader.index + packageHeader[0].length);
  const nextSection = remainder.search(/^\[[^\]]+\]\s*$/m);
  const packageSection = nextSection === -1 ? remainder : remainder.slice(0, nextSection);
  const version = packageSection.match(/^version\s*=\s*"([^"]+)"\s*$/m)?.[1];
  if (!version) {
    throw new Error("Cargo.toml [package] has no version");
  }
  return version;
}

export function createReleasePlan(requestedTag = "") {
  const version = packageVersion();
  const expectedTag = `v${version}`;
  const tag = requestedTag || expectedTag;
  if (tag !== expectedTag) {
    throw new Error(`release tag ${tag} does not match Cargo package version ${version}`);
  }
  return {
    schema_version: 1,
    repository: "samjingwen/truespec",
    version,
    tag,
    matrix: {
      include: releaseTargets,
    },
  };
}

function writeGitHubOutput(plan) {
  const output = process.env.GITHUB_OUTPUT;
  if (!output) {
    return;
  }
  fs.appendFileSync(
    output,
    [
      `version=${plan.version}`,
      `tag=${plan.tag}`,
      `matrix=${JSON.stringify(plan.matrix)}`,
      "",
    ].join("\n"),
  );
}

if (path.resolve(process.argv[1] ?? "") === fileURLToPath(import.meta.url)) {
  try {
    const plan = createReleasePlan(process.argv[2] ?? "");
    writeGitHubOutput(plan);
    process.stdout.write(`${JSON.stringify(plan, null, 2)}\n`);
  } catch (error) {
    process.stderr.write(`${error.message}\n`);
    process.exitCode = 1;
  }
}
