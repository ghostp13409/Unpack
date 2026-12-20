/** Plain-word helpers for the profile, the terminal check and the logins table. No screens in here. */
import type { Account, Profile, TerminalCheck, ToolState } from "./types";

export const HERDR_URL = "https://herdr.dev";
export const OWNER_NOTES_MAX = 3000;

export const EMPTY_PROFILE: Profile = {
  owner_notes: "",
  update_sources: "",
  default_folder: "",
  home: "",
  editor_cmd: "",
  terminal: "",
  subagent_model: "",
  onboarded: true,
  accounts: [],
  account_default: "",
};

export type Mark = "ok" | "warn" | "no";
export interface ToolLine {
  key: "herdr_app" | "herdr" | "claude";
  label: string;
  text: string;
  mark: Mark;
}

const LABELS: Record<ToolLine["key"], string> = {
  herdr_app: "Herdr desktop app",
  herdr: "Herdr terminal version",
  claude: "Claude Code",
};

/** "found and running", "found, not running", "not found", with the reason added when there is one. */
export function toolText(state: ToolState): { text: string; mark: Mark } {
  const detail = state.detail.trim();
  if (!state.found) return { text: detail ? `not found (${detail})` : "not found", mark: "no" };
  if (state.running) return { text: detail ? `found and running (${detail})` : "found and running", mark: "ok" };
  return { text: detail ? `found, not running (${detail})` : "found, not running", mark: "warn" };
}

/** One line per tool, in the order a person thinks of them. */
export function terminalLines(check: TerminalCheck): ToolLine[] {
  return (["herdr_app", "herdr", "claude"] as const).map((key) => ({ key, label: LABELS[key], ...toolText(check[key]) }));
}

/** True when neither Herdr is on the computer: the screen then points to where to get it. */
export function needsHerdr(check: TerminalCheck): boolean {
  return !check.herdr_app.found && !check.herdr.found;
}

/** The sentence under the lines: where sessions will open. */
export function pickedLine(check: TerminalCheck, chosen: Profile["terminal"]): string {
  if (chosen === "herdr-app") return "Sessions open in the Herdr desktop app (your choice).";
  if (chosen === "herdr") return "Sessions open in the Herdr terminal version (your choice).";
  if (check.picked === "herdr-app") return "Sessions will open in the Herdr desktop app.";
  if (check.picked === "herdr") return "Sessions will open in the Herdr terminal version.";
  return needsHerdr(check) ? "Herdr is needed to run sessions." : "Open Herdr, then check again.";
}

// ---- the logins table ----

export interface LoginRow {
  name: string;
  command: string;
  config_dir: string;
}

const NAME_OK = /^[A-Za-z0-9_-]+$/;

/** A row with nothing in it is just an empty line in the table. */
export const rowIsEmpty = (r: LoginRow) => !r.name.trim() && !r.command.trim() && !r.config_dir.trim();

/**
 * Checks the table before it is saved. Empty rows are dropped. Each name is needed, simple and
 * only used once. Command and config folder stay optional. The returned list is trimmed.
 */
export function validateLogins(rows: LoginRow[]): { accounts: Account[]; errors: string[] } {
  const errors: string[] = [];
  const accounts: Account[] = [];
  const seen = new Set<string>();
  rows.forEach((r, i) => {
    if (rowIsEmpty(r)) return;
    const name = r.name.trim();
    const where = `Row ${i + 1}`;
    if (!name) {
      errors.push(`${where}: give the login a name.`);
      return;
    }
    if (!NAME_OK.test(name)) {
      errors.push(`${where}: use letters, numbers, - or _ in the name.`);
      return;
    }
    const key = name.toLowerCase();
    if (seen.has(key)) {
      errors.push(`${where}: "${name}" is used twice.`);
      return;
    }
    seen.add(key);
    accounts.push({ name, command: r.command.trim(), config_dir: r.config_dir.trim() });
  });
  return { accounts, errors };
}

/** The default login must be one of the saved ones; anything else means the plain command. */
export function fixDefault(accounts: Account[], current: string): string {
  return accounts.some((a) => a.name === current) ? current : "";
}

export interface LoginOption {
  value: string;
  label: string;
}

type LoginSource = Pick<Profile, "accounts"> & Partial<Pick<Profile, "account_default">>;

/** A saved login with a command and no config folder is the standard login, already named. */
const standsForStandard = (a: Account) => a.config_dir.trim() === "" && a.command.trim() !== "";

/**
 * What the pickers offer (new front desk, a desk's account menu, a task's account menu).
 * The standard login is always there, unless a saved login already stands for it. Then the saved logins.
 */
export function loginOptions(profile: LoginSource): LoginOption[] {
  const def = fixDefault(profile.accounts, profile.account_default ?? "");
  const opts: LoginOption[] = [];
  if (!profile.accounts.some(standsForStandard)) opts.push({ value: "", label: def === "" ? "Standard login (default)" : "Standard login" });
  for (const a of profile.accounts) opts.push({ value: a.name, label: a.name === def ? `${a.name} (default)` : a.name });
  return opts;
}

/** The picker is only worth showing when there is a real choice. */
export const hasLoginChoice = (profile: LoginSource) => loginOptions(profile).length > 1;

/** The saved login that stands for the standard one, if any (its name). */
export const standardName = (profile: Pick<Profile, "accounts">): string | null => profile.accounts.find(standsForStandard)?.name ?? null;

/** The short name of a login for a chip: its name; for the standard one, the saved name that stands for it, else "standard". */
export const loginName = (account: string, profile?: Pick<Profile, "accounts"> | null) => account.trim() || (profile && standardName(profile)) || "standard";

/** True when the option `value` is the login in use (`""` matches the saved login that stands for the standard one). */
export const isCurrentLogin = (value: string, current: string, profile: Pick<Profile, "accounts">) =>
  value === current || (current.trim() === "" && value !== "" && value === standardName(profile));

// ---- the welcome's "how you work" answers ----

/** Adds the two welcome answers to what is already in the notes; never more than the limit. */
export function composeNotes(existing: string, runWith: string, rules: string): string {
  const lines: string[] = [];
  if (existing.trim()) lines.push(existing.trim());
  if (runWith.trim()) lines.push(`I run my work with: ${runWith.trim().replace(/\s*\n\s*/g, " ")}`);
  if (rules.trim()) lines.push(`Always or never: ${rules.trim().replace(/\s*\n\s*/g, " ")}`);
  return lines.join("\n").slice(0, OWNER_NOTES_MAX);
}
