import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { packageVersion, releaseTargets } from "./release-plan.mjs";

function sha256(file) {
  return createHash("sha256").update(fs.readFileSync(file)).digest("hex");
}

function requiredFile(directory, name) {
  const file = path.join(directory, name);
  if (!fs.statSync(file, { throwIfNoEntry: false })?.isFile()) {
    throw new Error(`required release artifact is missing: ${name}`);
  }
  return file;
}

function sidecarDigest(file, expectedName) {
  const match = fs.readFileSync(file, "utf8").match(/^([0-9a-f]{64})  ([^\r\n]+)\r?\n?$/);
  if (!match) {
    throw new Error(`malformed SHA-256 sidecar: ${path.basename(file)}`);
  }
  if (match[2] !== expectedName) {
    throw new Error(`SHA-256 sidecar names ${match[2]}, expected ${expectedName}`);
  }
  return match[1];
}

function argumentsFrom(commandLine) {
  const values = new Map();
  for (let index = 0; index < commandLine.length; index += 2) {
    const key = commandLine[index];
    const value = commandLine[index + 1];
    if (!key?.startsWith("--") || !value) {
      throw new Error("usage: release-manifest.mjs --dir <path> --tag <tag> --commit <sha>");
    }
    values.set(key.slice(2), value);
  }
  return values;
}

export function createReleaseManifest({ directory, tag, commit }) {
  const version = packageVersion();
  if (tag !== `v${version}`) {
    throw new Error(`release tag ${tag} does not match Cargo package version ${version}`);
  }
  if (!/^[0-9a-f]{40}$/.test(commit)) {
    throw new Error("release commit must be a lowercase 40-character Git SHA");
  }

  const installer = requiredFile(directory, "install.sh");
  const artifacts = [
    {
      name: "install.sh",
      kind: "installer",
      sha256: sha256(installer),
    },
  ];

  for (const { target, platform } of releaseTargets) {
    const archiveName = `truespec-${target}.tar.gz`;
    const checksumName = `${archiveName}.sha256`;
    const archive = requiredFile(directory, archiveName);
    const checksum = requiredFile(directory, checksumName);
    const archiveDigest = sha256(archive);
    if (sidecarDigest(checksum, archiveName) !== archiveDigest) {
      throw new Error(`checksum mismatch for ${archiveName}`);
    }
    artifacts.push({
      name: archiveName,
      kind: "archive",
      target,
      platform,
      sha256: archiveDigest,
      checksum: {
        name: checksumName,
        sha256: sha256(checksum),
      },
    });
  }

  const manifest = {
    schema_version: 1,
    release: {
      repository: "samjingwen/truespec",
      tag,
      version,
      commit,
    },
    artifacts,
  };
  const manifestPath = path.join(directory, "dist-manifest.json");
  fs.writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`);

  const aggregateFiles = [
    installer,
    manifestPath,
    ...releaseTargets.flatMap(({ target }) => {
      const archive = requiredFile(directory, `truespec-${target}.tar.gz`);
      return [archive, requiredFile(directory, `${path.basename(archive)}.sha256`)];
    }),
  ].sort((left, right) => path.basename(left).localeCompare(path.basename(right)));
  fs.writeFileSync(
    path.join(directory, "sha256.sum"),
    `${aggregateFiles
      .map((file) => `${sha256(file)}  ${path.basename(file)}`)
      .join("\n")}\n`,
  );

  const rows = releaseTargets
    .map(
      ({ target, platform }) =>
        `| [truespec-${target}.tar.gz](https://github.com/samjingwen/truespec/releases/download/${tag}/truespec-${target}.tar.gz) | ${platform} |`,
    )
    .join("\n");
  const notes = `## Install

\`\`\`sh
curl --proto '=https' --proto-redir '=https' --tlsv1.2 -LsSf \\
  https://github.com/samjingwen/truespec/releases/latest/download/install.sh |
  sh
\`\`\`

## Archives

| Archive | Platform |
| --- | --- |
${rows}

Every archive has a SHA-256 sidecar.
Release artifacts can also be verified with \`gh attestation verify <file> --repo samjingwen/truespec\`.
`;
  fs.writeFileSync(path.join(directory, "release-notes.md"), notes);
  return manifest;
}

if (path.resolve(process.argv[1] ?? "") === fileURLToPath(import.meta.url)) {
  try {
    const values = argumentsFrom(process.argv.slice(2));
    const manifest = createReleaseManifest({
      directory: path.resolve(values.get("dir") ?? ""),
      tag: values.get("tag") ?? "",
      commit: values.get("commit") ?? "",
    });
    process.stdout.write(
      `Prepared ${manifest.artifacts.length} release artifacts for ${manifest.release.tag}.\n`,
    );
  } catch (error) {
    process.stderr.write(`${error.message}\n`);
    process.exitCode = 1;
  }
}
