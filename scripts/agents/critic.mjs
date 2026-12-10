#!/usr/bin/env node
// `node scripts/agents/critic.mjs --spec <draft> | --breakdown <draft> [--routing <file>]`
// The fresh-context critic of a draft spec or ticket breakdown (docs/agents/critic.md). It picks the first eligible
// candidate in routing.json's `critic` list. Gemini (`agy`) runs read-only in a throwaway folder holding a worktree of
// this repository's HEAD, where scripts/review/deny-hook.mjs allows only reads inside that folder, and answers in a
// JSON schema; its findings are printed after a `critic: agy <model>` line. A Claude candidate is not run: its model,
// effort and prompt are printed for the orchestrator to pass to a fresh subagent.
// Copied from plotkeeper's scripts/agents/delegate.mjs (2026-12-10), critic only. The hook set-up, the agy arguments,
// the quota reading and its floors come from the outside review, as delegate.mjs takes them there.
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { agyArgs, allowedReads, FLOORS, hookDecisions, quotaLeft, readOnly, underFloors } from "../review/outside-review.mjs";

const MINUTES = 15;

const KINDS = {
  spec: {
    critic: `You are the critic of a draft spec for this repository. Check every claim of the draft against the repository. Mark each claim verified, with its file:line or a command and its output, or unverified. Flag contradictions with AGENTS.md, the decision records in docs/decisions/, docs/knowledge/model.md, GLOSSARY.md and existing code. Report gaps: anything a later milestone the draft names will need that the draft neither builds nor lists as out of scope. Rate each finding high, medium or low. You can change nothing: answer with your findings only.`,
    draft: "The draft",
  },
  breakdown: {
    critic: `You are the critic of a draft ticket breakdown for this repository: a spec, then the tickets it is cut into, each with its route and its blockers. Routing rules: a ticket is cheap only when the spec settles every choice, its acceptance criteria are checkable by stated tests, it touches no risk area (persistence, stored or wire types, queues, concurrency, a trust boundary) and no UI, it changes no architecture (no new module boundary or public interface), and it edits about three source files at most; a well-specified ticket outside the risk areas that misses another rule is medium; a ticket in a risk area or with any design left open is strong. Effort is medium unless the reason names a risk area or an edge case the stated tests cannot check. Report each route that breaks these rules; each place the breakdown departs from the spec's plan; each choice left open that is the owner's to make; each blocker the blocked ticket uses nothing from; each Testing Decisions item or user story of the spec that no ticket owns; and the largest ticket's prerequisite refactors that could be their own ticket. Mark each claim verified, with its file:line or a command and its output, or unverified. Rate each finding high, medium or low. You can change nothing: answer with your findings only.`,
    draft: "The breakdown, with its spec",
  },
};

const brief = (kind) => `${KINDS[kind].critic}

${KINDS[kind].draft}:

`;

// Gemini's read tool takes absolute paths only, and the draft is a file it reads rather than text in the prompt.
const geminiBrief = (folder, kind) => `${KINDS[kind].critic}

Your only working tool is read_file, and it takes absolute paths only. Do not try to write a file or run a command: those calls are denied, and so is a read outside ${folder}. Where you would run a command, read the files instead, and cite what you read as file:line.

- ${KINDS[kind].draft}: ${folder}/review/draft.md
- Every file of the repository, one absolute path a line: ${folder}/review/tree.txt
- The repository: ${folder}/repo

Give each finding its severity (high, medium or low), the claim it is about, its status (verified, unverified or contradiction), the evidence as file:line, and one sentence saying what is wrong.
`;

const SCHEMA = {
  type: "object",
  properties: {
    findings: {
      type: "array",
      items: {
        type: "object",
        properties: {
          severity: { type: "string" },
          claim: { type: "string" },
          status: { type: "string" },
          evidence: { type: "string" },
          summary: { type: "string" },
        },
        required: ["severity", "claim", "status", "evidence", "summary"],
      },
    },
  },
  required: ["findings"],
};

const safe = (f, otherwise) => {
  try {
    return f();
  } catch {
    return otherwise;
  }
};

const percent = (fraction) => `${Math.round(fraction * 100)}%`;

/** Why the candidate cannot be picked now, or null when it can. */
const shortOf = (candidate) => {
  const floors = FLOORS[candidate.cli];
  if (!floors) return null;
  const left = quotaLeft();
  const name = `${candidate.cli} ${candidate.model}`;
  const windows = Object.keys(floors);
  const under = underFloors(floors, left);
  if (under === "unread") return `${name} gave no quota reading`;
  if (!under.length) return null;
  return `${name} has ${windows.map((w) => `${percent(left[w])} of its ${w} window`).join(" and ")} left, under its floors of ${windows.map((w) => percent(floors[w])).join(" and ")}`;
};

/** The verdict of a finished Gemini run: its findings as text, or why it gave none. */
const outcome = ({ status, signal, error, stdout, stderr, reads }) => {
  if (status === 3 || signal) return { failed: `was cut at ${MINUTES} minutes` };
  if (error) return { failed: `failed: ${error.message}` };
  if (status !== 0) return { failed: `failed: exit ${status}${stderr.trim() ? `: ${stderr.trim().split("\n").at(-1).slice(0, 200)}` : ""}` };
  const result = safe(() => JSON.parse(stdout), null);
  if (!result) return { failed: "failed: its answer is not JSON" };
  const conversation = `conversation ${result.conversation_id ?? "unknown"}`;
  if (result.status !== "SUCCESS") return { failed: `failed: status ${result.status} (${conversation})` };
  const findings = result.structured_output?.findings;
  if (!Array.isArray(findings)) {
    const pointer = result.response?.match(/\[([^\]]+)\]\(file:/)?.[1];
    return { failed: pointer ? `answered only with a pointer to ${pointer} (${conversation})` : `answered nothing (${conversation})` };
  }
  if (!reads) return { failed: `read no file, so it saw no draft (${conversation})` };
  if (!findings.length) return { answer: "No findings." };
  return { answer: findings.map((f, i) => `${i + 1}. ${f.severity}, ${f.status}: ${f.claim}\n   Evidence: ${f.evidence}\n   ${f.summary}`).join("\n") };
};

/** One headless, read-only Gemini run over `draft`, in a throwaway folder holding a worktree of HEAD. */
const runAgy = (model, draft, kind) => {
  const git = (...args) => execFileSync("git", args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  const folder = realpathSync(mkdtempSync(join(tmpdir(), "critic-")));
  const repo = join(folder, "repo");
  const log = join(folder, "hook.log");
  try {
    git("worktree", "add", "--quiet", "--detach", repo, "HEAD");
    mkdirSync(join(folder, "review"));
    writeFileSync(join(folder, "review/draft.md"), draft);
    const tree = git("-C", repo, "ls-tree", "-r", "--name-only", "HEAD").split("\n").filter(Boolean);
    writeFileSync(join(folder, "review/tree.txt"), tree.map((path) => join(repo, path)).join("\n") + "\n");
    writeFileSync(join(folder, "review/schema.json"), JSON.stringify(SCHEMA));
    readOnly(folder, log);
    const args = agyArgs({ model }, { schema: join(folder, "review/schema.json"), prompt: geminiBrief(folder, kind) });
    const ran = spawnSync("agy", args, { cwd: folder, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: (MINUTES + 1) * 60_000, maxBuffer: 64 * 1024 * 1024 });
    return outcome({ ...ran, reads: allowedReads(hookDecisions(log)) });
  } catch (error) {
    return { failed: `failed: ${error.message.split("\n")[0]}` };
  } finally {
    safe(() => git("worktree", "remove", "--force", repo));
    rmSync(folder, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
    safe(() => git("worktree", "prune"));
  }
};

const named = (c) => [`critic: ${c.cli} ${c.model}`, c.effort && `effort ${c.effort}`].filter(Boolean).join(" ");

const pickCritic = (kind, path, routing) => {
  let why = null;
  const draft = readFileSync(path, "utf8");
  for (const candidate of JSON.parse(readFileSync(routing, "utf8")).critic) {
    const short = shortOf(candidate);
    if (short) {
      why = short;
      continue;
    }
    if (candidate.cli !== "agy") return `${[named(candidate), why && `why: ${why}`].filter(Boolean).join("\n")}\n\n${(brief(kind) + draft).trimEnd()}`;
    const { answer, failed } = runAgy(candidate.model, draft, kind);
    if (answer) return `${named(candidate)}\n\n${answer.trimEnd()}`;
    why = `${candidate.cli} ${candidate.model} ${failed}`;
  }
  throw new Error(`no critic candidate is eligible: ${why}`);
};

const usage = "usage: critic.mjs --spec <draft> | --breakdown <draft> [--routing <file>]";
const flags = { routing: join(import.meta.dirname, "routing.json") };
const argv = process.argv.slice(2);
for (let i = 0; i < argv.length; i += 2) {
  const name = argv[i]?.replace(/^--/, "");
  if (!["spec", "breakdown", "routing"].includes(name) || argv[i + 1] === undefined) {
    console.error(usage);
    process.exit(2);
  }
  flags[name] = argv[i + 1];
}
if (!flags.spec === !flags.breakdown) {
  console.error(usage);
  process.exit(2);
}
const kind = flags.spec ? "spec" : "breakdown";
console.log(pickCritic(kind, flags[kind], flags.routing));
