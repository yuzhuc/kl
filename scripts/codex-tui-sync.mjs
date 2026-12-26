#!/usr/bin/env node
// Tracks Codex TUI main and verifies the reference contract used by kl-tui.
// This script never fetches by itself: CI checks out Codex first, then runs it.

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const options = {
  upstream: path.join(root, "demo", "codex"),
  manifest: path.join(root, "tui", "parity", "codex-main.json"),
  report: null,
  update: false,
  verified: null,
};

for (let index = 0; index < args.length; index += 1) {
  const arg = args[index];
  if (arg === "--update") options.update = true;
  else if (arg === "--upstream") options.upstream = path.resolve(args[++index] ?? "");
  else if (arg === "--manifest") options.manifest = path.resolve(args[++index] ?? "");
  else if (arg === "--report") options.report = path.resolve(args[++index] ?? "");
  else if (arg === "--verified") options.verified = args[++index] ?? "";
  else if (arg === "--help" || arg === "-h") {
    console.log(
      "usage: node scripts/codex-tui-sync.mjs [--upstream DIR] [--manifest FILE] [--report FILE] [--update --verified COMMIT]",
    );
    process.exit(0);
  } else {
    console.error(`unknown argument: ${arg}`);
    process.exit(64);
  }
}

const defaultSources = [
  "codex-rs/tui/src/tui/frame_rate_limiter.rs",
  "codex-rs/tui/src/tui/frame_requester.rs",
  "codex-rs/tui/src/motion.rs",
  "codex-rs/tui/src/shimmer.rs",
  "codex-rs/tui/src/empty_state_animation.rs",
  "codex-rs/tui/src/empty_state_animation/geometry.rs",
  "codex-rs/tui/src/empty_state_animation/lighting.rs",
  "codex-rs/tui/src/empty_state_animation/sequence.rs",
  "codex-rs/tui/src/empty_state_animation/renderer.rs",
  "codex-rs/tui/src/keymap/bindings.rs",
  "codex-rs/tui/src/keymap/chords.rs",
  "codex-rs/tui/src/bottom_pane/textarea.rs",
  "codex-rs/tui/src/pager_overlay.rs",
];

function git(cwd, ...gitArgs) {
  return execFileSync("git", gitArgs, { cwd, encoding: "utf8" }).trim();
}

function read(relativePath) {
  return fs.readFileSync(path.join(options.upstream, relativePath), "utf8");
}

function numberMatch(source, pattern, label) {
  const match = source.match(pattern);
  if (!match) throw new Error(`cannot extract ${label}`);
  return Number(match[1].replaceAll("_", ""));
}

function extractCodexContract() {
  const frameLimiter = read("codex-rs/tui/src/tui/frame_rate_limiter.rs");
  const motion = read("codex-rs/tui/src/motion.rs");
  const shimmer = read("codex-rs/tui/src/shimmer.rs");
  const emptyState = read("codex-rs/tui/src/empty_state_animation.rs");
  const sequence = read("codex-rs/tui/src/empty_state_animation/sequence.rs");
  const renderer = read("codex-rs/tui/src/empty_state_animation/renderer.rs");
  const spinDuration = numberMatch(
    sequence,
    /SPIN_DURATION:\s*Duration\s*=\s*Duration::from_millis\([^)]*?([\d_]+)\s*\)/s,
    "SPIN_DURATION",
  );
  const loopMs = Math.round(
    numberMatch(sequence, /LOOP_SECONDS:\s*f64\s*=\s*([\d.]+)\s*;/s, "LOOP_SECONDS") * 1000,
  );
  const settledPhase = numberMatch(
    emptyState,
    /SETTLED_BLOSSOM:\s*f64\s*=\s*([\d.]+)\s*;/s,
    "SETTLED_BLOSSOM",
  );
  return {
    target_frame_interval_ns: numberMatch(
      frameLimiter,
      /MIN_FRAME_INTERVAL:\s*Duration\s*=\s*Duration::from_nanos\([^)]*?([\d_]+)\s*\)/s,
      "MIN_FRAME_INTERVAL",
    ),
    loading_frame_interval_ms: numberMatch(
      motion,
      /LOADING_FRAME_INTERVAL:\s*Duration\s*=\s*Duration::from_millis\([^)]*?([\d_]+)\s*\)/s,
      "LOADING_FRAME_INTERVAL",
    ),
    activity_blink_interval_ms: numberMatch(
      motion,
      /elapsed\.as_millis\(\)\s*\/\s*(\d+)/s,
      "activity blink interval",
    ),
    shimmer_period_ms: Math.round(
      numberMatch(shimmer, /let\s+sweep_seconds\s*=\s*([\d.]+)f32\s*;/s, "shimmer sweep") * 1000,
    ),
    shimmer_padding: numberMatch(
      shimmer,
      /let\s+padding\s*=\s*(\d+)usize\s*;/s,
      "shimmer padding",
    ),
    shimmer_band_half_width: Math.round(
      numberMatch(
        shimmer,
        /let\s+band_half_width\s*=\s*([\d.]+)\s*;/s,
        "shimmer band",
      ),
    ),
    logo_fade_ms: numberMatch(
      sequence,
      /STATIC_FADE:\s*Duration\s*=\s*Duration::from_millis\([^)]*?([\d_]+)\s*\)/s,
      "STATIC_FADE",
    ),
    logo_loop_ms: loopMs,
    logo_static_opacity_permille: Math.round(
      numberMatch(sequence, /STATIC_OPACITY:\s*f32\s*=\s*([\d.]+)\s*;/s, "STATIC_OPACITY") * 1000,
    ),
    empty_state_frame_interval_ms: numberMatch(
      emptyState,
      /FRAME_INTERVAL:\s*Duration\s*=\s*Duration::from_millis\([^)]*?([\d_]+)\s*\)/s,
      "FRAME_INTERVAL",
    ),
    empty_state_spin_duration_ms: spinDuration,
    empty_state_replay_spin_ms: Math.round(spinDuration - settledPhase * loopMs),
    empty_state_settled_phase_permille: Math.round(settledPhase * 1000),
    empty_state_stage_rows: numberMatch(
      emptyState,
      /const\s+STAGE_ROWS:\s*u16\s*=\s*(\d+)\s*;/s,
      "STAGE_ROWS",
    ),
    empty_state_min_stage_rows: numberMatch(
      emptyState,
      /const\s+MIN_STAGE_ROWS:\s*u16\s*=\s*(\d+)\s*;/s,
      "MIN_STAGE_ROWS",
    ),
    empty_state_max_columns: numberMatch(
      renderer,
      /MAX_COLUMNS:\s*u16\s*=\s*(\d+)\s*;/s,
      "MAX_COLUMNS",
    ),
    empty_state_max_rows: numberMatch(
      renderer,
      /MAX_ROWS:\s*u16\s*=\s*(\d+)\s*;/s,
      "MAX_ROWS",
    ),
  };
}
function extractKlContract() {
  const motion = fs.readFileSync(path.join(root, "tui", "src", "motion.rs"), "utf8");
  const emptyState = fs.readFileSync(
    path.join(root, "tui", "src", "ui", "empty_state", "mod.rs"),
    "utf8",
  );
  const sequence = fs.readFileSync(
    path.join(root, "tui", "src", "ui", "empty_state", "sequence.rs"),
    "utf8",
  );
  const renderer = fs.readFileSync(
    path.join(root, "tui", "src", "ui", "empty_state", "renderer.rs"),
    "utf8",
  );
  return {
    target_frame_interval_ns: numberMatch(
      motion,
      /TARGET_FRAME_INTERVAL:\s*Duration\s*=\s*Duration::from_nanos\([^)]*?([\d_]+)\s*\)/s,
      "KL TARGET_FRAME_INTERVAL",
    ),
    loading_frame_interval_ms: numberMatch(
      motion,
      /LOADING_FRAME_INTERVAL:\s*Duration\s*=\s*Duration::from_millis\([^)]*?([\d_]+)\s*\)/s,
      "KL LOADING_FRAME_INTERVAL",
    ),
    activity_blink_interval_ms: numberMatch(
      motion,
      /ACTIVITY_BLINK_INTERVAL:\s*Duration\s*=\s*Duration::from_millis\([^)]*?([\d_]+)\s*\)/s,
      "KL ACTIVITY_BLINK_INTERVAL",
    ),
    shimmer_period_ms: numberMatch(
      motion,
      /SHIMMER_PERIOD:\s*Duration\s*=\s*Duration::from_millis\([^)]*?([\d_]+)\s*\)/s,
      "KL SHIMMER_PERIOD",
    ),
    shimmer_padding: numberMatch(
      motion,
      /SHIMMER_PADDING:\s*usize\s*=\s*(\d+)\s*;/s,
      "KL SHIMMER_PADDING",
    ),
    shimmer_band_half_width: Math.round(
      numberMatch(
        motion,
        /SHIMMER_BAND_HALF_WIDTH:\s*f64\s*=\s*([\d.]+)\s*;/s,
        "KL SHIMMER_BAND_HALF_WIDTH",
      ),
    ),
    logo_fade_ms: numberMatch(
      motion,
      /LOGO_FADE:\s*Duration\s*=\s*Duration::from_millis\([^)]*?([\d_]+)\s*\)/s,
      "KL LOGO_FADE",
    ),
    logo_loop_ms: numberMatch(
      motion,
      /LOGO_LOOP:\s*Duration\s*=\s*Duration::from_millis\([^)]*?([\d_]+)\s*\)/s,
      "KL LOGO_LOOP",
    ),
    logo_static_opacity_permille: Math.round(
      numberMatch(
        sequence,
        /STATIC_OPACITY:\s*f32\s*=\s*([\d.]+)\s*;/s,
        "KL STATIC_OPACITY",
      ) * 1000,
    ),
    empty_state_frame_interval_ms: numberMatch(
      emptyState,
      /FRAME_INTERVAL:\s*Duration\s*=\s*Duration::from_millis\([^)]*?([\d_]+)\s*\)/s,
      "KL EMPTY STATE FRAME_INTERVAL",
    ),
    empty_state_spin_duration_ms: numberMatch(
      sequence,
      /SPIN_DURATION:\s*Duration\s*=\s*Duration::from_millis\([^)]*?([\d_]+)\s*\)/s,
      "KL SPIN_DURATION",
    ),
    empty_state_replay_spin_ms: numberMatch(
      sequence,
      /REPLAY_SPIN:\s*Duration\s*=\s*Duration::from_millis\([^)]*?([\d_]+)\s*\)/s,
      "KL REPLAY_SPIN",
    ),
    empty_state_settled_phase_permille: Math.round(
      numberMatch(
        sequence,
        /SETTLED_PHASE:\s*f64\s*=\s*([\d.]+)\s*;/s,
        "KL SETTLED_PHASE",
      ) * 1000,
    ),
    empty_state_stage_rows: numberMatch(
      emptyState,
      /STAGE_ROWS:\s*u16\s*=\s*(\d+)\s*;/s,
      "KL STAGE_ROWS",
    ),
    empty_state_min_stage_rows: numberMatch(
      emptyState,
      /MIN_STAGE_ROWS:\s*u16\s*=\s*(\d+)\s*;/s,
      "KL MIN_STAGE_ROWS",
    ),
    empty_state_max_columns: numberMatch(
      renderer,
      /MAX_COLUMNS:\s*u16\s*=\s*(\d+)\s*;/s,
      "KL MAX_COLUMNS",
    ),
    empty_state_max_rows: numberMatch(
      renderer,
      /MAX_ROWS:\s*u16\s*=\s*(\d+)\s*;/s,
      "KL MAX_ROWS",
    ),
  };
}
function extractCodexIdentity() {
  const commit = git(options.upstream, "rev-parse", "HEAD");
  return {
    reference_commit: commit,
    reference_commit_date: git(options.upstream, "show", "-s", "--format=%cs", "HEAD"),
    reference_subject: git(options.upstream, "show", "-s", "--format=%s", "HEAD"),
    codex_tui_tree: git(options.upstream, "rev-parse", "HEAD:codex-rs/tui"),
  };
}

function diffContract(expected, actual) {
  const keys = new Set([...Object.keys(expected), ...Object.keys(actual)]);
  return [...keys].flatMap((key) =>
    expected[key] === actual[key] ? [] : [{ key, expected: expected[key], actual: actual[key] }],
  );
}
const manifest = JSON.parse(fs.readFileSync(options.manifest, "utf8"));
const codexContract = extractCodexContract();
const codexIdentity = extractCodexIdentity();
const klContract = extractKlContract();
const localDiffs = diffContract(manifest.contract, klContract);
const upstreamContractDiffs = diffContract(manifest.contract, codexContract);
const upstreamIdentityDrift =
  manifest.reference_commit !== codexIdentity.reference_commit ||
  manifest.codex_tui_tree !== codexIdentity.codex_tui_tree;
const missingSources = defaultSources.filter(
  (source) => !fs.existsSync(path.join(options.upstream, source)),
);

const report = {
  schema: 1,
  checked_at: new Date().toISOString(),
  manifest_commit: manifest.reference_commit,
  upstream: codexIdentity,
  contract: codexContract,
  local_contract: klContract,
  local_contract_diffs: localDiffs,
  upstream_contract_diffs: upstreamContractDiffs,
  upstream_identity_drift: upstreamIdentityDrift,
  missing_sources: missingSources,
};

if (options.report) {
  fs.writeFileSync(options.report, `${JSON.stringify(report, null, 2)}\n`, "utf8");
}

if (options.update) {
  if (localDiffs.length > 0) {
    console.error("refusing to update manifest: KL motion contract differs", localDiffs);
    process.exit(2);
  }
  if (options.verified !== codexIdentity.reference_commit) {
    console.error(
      `refusing to update manifest without --verified ${codexIdentity.reference_commit} after reviewing the parity diff`,
    );
    process.exit(64);
  }
  const updated = {
    ...manifest,
    ...codexIdentity,
    contract: codexContract,
    sources: defaultSources,
  };
  fs.writeFileSync(options.manifest, `${JSON.stringify(updated, null, 2)}\n`, "utf8");
  console.log(`updated ${path.relative(root, options.manifest)} to ${codexIdentity.reference_commit}`);
  process.exit(0);
}

if (localDiffs.length > 0) {
  console.error("KL TUI motion contract differs from the verified Codex contract:");
  for (const diff of localDiffs) {
    console.error(`  ${diff.key}: expected ${diff.expected}, got ${diff.actual}`);
  }
  process.exit(2);
}
if (missingSources.length > 0) {
  console.error(`tracked Codex TUI sources are missing:\n  ${missingSources.join("\n  ")}`);
  process.exit(1);
}
if (upstreamIdentityDrift || upstreamContractDiffs.length > 0) {
  console.error("Codex TUI upstream drift detected:");
  if (manifest.reference_commit !== codexIdentity.reference_commit) {
    console.error(
      `  commit: verified ${manifest.reference_commit}, upstream ${codexIdentity.reference_commit}`,
    );
  }
  if (manifest.codex_tui_tree !== codexIdentity.codex_tui_tree) {
    console.error(
      `  tui tree: verified ${manifest.codex_tui_tree}, upstream ${codexIdentity.codex_tui_tree}`,
    );
  }
  for (const diff of upstreamContractDiffs) {
    console.error(`  ${diff.key}: verified ${diff.expected}, upstream ${diff.actual}`);
  }
  process.exit(1);
}
console.log(
  `Codex TUI parity reference is current: ${codexIdentity.reference_commit} (${codexIdentity.reference_commit_date})`,
);