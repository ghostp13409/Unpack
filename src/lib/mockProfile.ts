/**
 * Browser-preview stand-ins for the profile, the terminal check and bringing in Herdr sessions.
 * URL hash keys (see devHash.ts): welcome=1 starts with the welcome sheet, logins=1 with two logins,
 * noherdr=1 with no Herdr found.
 */
import type { ImportCandidate, ImportDone, ImportItem, ImportName, Profile, TerminalCheck } from "./types";

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** True when the hash holds `key=1`. Read once, when the mock is made. */
export function hashFlag(key: string): boolean {
  if (typeof location === "undefined") return false;
  return new URLSearchParams(location.hash.slice(1)).get(key) === "1";
}

const cand = (terminal: string, herdr_space: string, tab: string, folder: string, status: ImportCandidate["status"]): ImportCandidate => ({
  terminal,
  herdr_space,
  herdr_space_id: `space-${herdr_space.toLowerCase()}`,
  tab,
  folder,
  status,
  conversation: status === "blocked" ? null : `c0ffee-${terminal}`,
});

const TIDY: Record<string, { space: string; title: string }> = {
  "term-1": { space: "Atlas", title: "Fix the Atlas loader" },
  "term-2": { space: "Atlas", title: "Draft the loader runbook" },
  "term-3": { space: "Beacon", title: "Check the alerts reach on-call" },
  "term-4": { space: "Beacon", title: "Build the status dashboard" },
  "term-5": { space: "Platform", title: "Review the staging firewall rules" },
  "term-6": { space: "Platform", title: "Reply to Alex about pricing" },
};

export function makeProfileApi() {
  let profile: Profile = {
    owner_notes: "",
    update_sources: "",
    default_folder: "",
    home: "",
    editor_cmd: "",
    terminal: "",
    subagent_model: "",
    onboarded: !hashFlag("welcome"),
    accounts: hashFlag("logins")
      ? [
          { name: "one", command: "", config_dir: "" },
          { name: "two", command: "claude-two", config_dir: "C:/Users/sam/.claude-two" },
        ]
      : [],
    account_default: "",
  };
  const noHerdr = hashFlag("noherdr");
  let candidates: ImportCandidate[] = [
    cand("term-1", "Atlas", "loader fix", "C:/projects/atlas", "working"),
    cand("term-2", "Atlas", "runbook", "C:/projects/atlas", "idle"),
    cand("term-3", "Beacon", "alerts", "C:/projects/beacon", "blocked"),
    cand("term-4", "Beacon", "dash", "C:/projects/beacon", "idle"),
    cand("term-5", "scratch", "tmp-1", "C:/projects/scratch", "idle"),
    cand("term-6", "scratch", "claude", "C:/projects", "idle"),
  ];

  return {
    async profileGet(): Promise<Profile> {
      await wait(40);
      return { ...profile, accounts: profile.accounts.map((a) => ({ ...a })) };
    },
    async profileSave(p: Profile): Promise<void> {
      profile = { ...p, accounts: p.accounts.map((a) => ({ ...a })) };
    },
    async terminalCheck(): Promise<TerminalCheck> {
      await wait(500);
      const notFound = { found: false, running: false, detail: "" };
      if (noHerdr) return { herdr_app: notFound, herdr: notFound, claude: { found: true, running: true, detail: "version 2.1.0" }, picked: null };
      return {
        herdr_app: { found: true, running: true, detail: "" },
        herdr: notFound,
        claude: { found: true, running: true, detail: "version 2.1.0" },
        picked: "herdr-app",
      };
    },
    async herdrImportList(): Promise<ImportCandidate[]> {
      await wait(400);
      return candidates.map((c) => ({ ...c }));
    },
    async herdrImportNames(items: ImportItem[]): Promise<ImportName[]> {
      await wait(1400);
      return items.map((i) => ({ terminal: i.terminal, space: TIDY[i.terminal]?.space ?? i.space, title: TIDY[i.terminal]?.title ?? i.title }));
    },
    async herdrImport(items: ImportItem[], closeTabs: boolean): Promise<ImportDone> {
      await wait(800);
      const chosen = candidates.filter((c) => items.some((i) => i.terminal === c.terminal));
      const left = closeTabs ? chosen.filter((c) => c.status === "working").map((c) => c.tab) : [];
      candidates = candidates.filter((c) => !chosen.includes(c));
      return { added: chosen.length, left_working: left };
    },
  };
}
