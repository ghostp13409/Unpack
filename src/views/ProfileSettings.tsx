import { Plus, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "../components/Button";
import { CommitText } from "../components/CommitText";
import { FolderField } from "../components/FolderField";
import { TerminalLines } from "../components/TerminalLines";
import * as api from "../lib/api";
import { fixDefault, hasLoginChoice, loginOptions, OWNER_NOTES_MAX, rowIsEmpty, validateLogins, type LoginRow } from "../lib/profile";
import type { Profile } from "../lib/types";
import { useProfile } from "../store/useProfile";
import { useStore } from "../store/useStore";

/** The profile this section edits, or null while it loads. */
function useProfileOrNull(): { profile: Profile; update: (patch: Partial<Profile>) => Promise<boolean> } | null {
  const profile = useProfile((s) => s.profile);
  const update = useProfile((s) => s.update);
  return profile ? { profile, update } : null;
}

export function HowIWorkSection() {
  const p = useProfileOrNull();
  if (!p) return null;
  const { profile, update } = p;
  return (
    <section className="settings-section">
      <h3>How I work</h3>
      <div className="settings-grid">
        <label htmlFor="how-sources">Where asks reach me</label>
        <CommitText
          id="how-sources"
          label="Where asks reach me"
          multiline
          rows={2}
          value={profile.update_sources}
          placeholder="Email, Teams, a ticket board…"
          onCommit={(t) => void update({ update_sources: t })}
        />
        <div className="hint">Front desks look here when you say "check for updates".</div>
        <label htmlFor="how-notes">About how I work</label>
        <CommitText
          id="how-notes"
          label="About how I work"
          multiline
          rows={5}
          maxLength={OWNER_NOTES_MAX}
          value={profile.owner_notes}
          placeholder="I run my work with VS Code. Projects are in C:/projects. Never push without asking."
          onCommit={(t) => void update({ owner_notes: t })}
        />
        <div className="hint">
          What I run my work with and where it is, and what a front desk should always or never do. {profile.owner_notes.length} of {OWNER_NOTES_MAX} characters.
        </div>
      </div>
    </section>
  );
}

const TERMINAL_CHOICES: { value: Profile["terminal"]; label: string; sub: string }[] = [
  { value: "", label: "Find out for me", sub: "(uses the desktop app when it is there)" },
  { value: "herdr-app", label: "Herdr desktop app", sub: "" },
  { value: "herdr", label: "Herdr terminal version", sub: "" },
];

export function SessionsSection() {
  const p = useProfileOrNull();
  if (!p) return null;
  const { profile, update } = p;
  return (
    <section className="settings-section">
      <h3>Where sessions run</h3>
      <div className="settings-grid">
        <label>Run them in</label>
        <div className="radio-group" role="radiogroup" aria-label="Where sessions run">
          {TERMINAL_CHOICES.map((c) => (
            <label className="radio" key={c.value || "auto"}>
              <input type="radio" name="terminal" checked={profile.terminal === c.value} onChange={() => void update({ terminal: c.value })} />
              {c.label} {c.sub && <span className="sub">{c.sub}</span>}
            </label>
          ))}
        </div>
        <label>What I found</label>
        <TerminalLines showClaude />
      </div>
    </section>
  );
}

export function ImportSection() {
  const setView = useStore((s) => s.setView);
  return (
    <section className="settings-section">
      <h3>Bring in my Herdr sessions</h3>
      <div className="settings-grid">
        <label>Sessions</label>
        <div className="inline">
          <Button onClick={() => setView("import")}>Bring in my Herdr sessions</Button>
        </div>
        <div className="hint">Turn the Claude Code sessions you already have in Herdr into tasks.</div>
      </div>
    </section>
  );
}

export function WelcomeAgainSection() {
  const p = useProfileOrNull();
  if (!p) return null;
  return (
    <section className="settings-section">
      <h3>Welcome</h3>
      <div className="settings-grid">
        <label>First-time questions</label>
        <div className="inline">
          <Button onClick={() => void p.update({ onboarded: false })}>Show the welcome again</Button>
        </div>
      </div>
    </section>
  );
}

export function FoldersSection() {
  const p = useProfileOrNull();
  if (!p) return null;
  const { profile, update } = p;
  return (
    <section className="settings-section">
      <h3>Folders</h3>
      <div className="settings-grid">
        <label>Projects folder</label>
        <FolderField
          label="Projects folder"
          value={profile.default_folder}
          placeholder="C:/projects"
          onCommit={(v) => void update({ default_folder: v.trim() })}
        />
        <div className="hint">Where a session starts when its space has no folder. Empty: a folder for each space inside Unpack's own folder.</div>
        <label>Unpack's own folder</label>
        <FolderField label="Unpack's own folder" value={profile.home} placeholder="Your user folder, in Unpack" onCommit={(v) => void update({ home: v.trim() })} />
        <div className="hint">Holds the folders Unpack makes for spaces and git working copies. Empty: a folder called Unpack in your user folder.</div>
      </div>
    </section>
  );
}

export function EditorSection() {
  const p = useProfileOrNull();
  if (!p) return null;
  const { profile, update } = p;
  return (
    <section className="settings-section">
      <h3>Editor</h3>
      <div className="settings-grid">
        <label htmlFor="editor-cmd">Command</label>
        <CommitText id="editor-cmd" label="Editor command" value={profile.editor_cmd} placeholder="code" onCommit={(t) => void update({ editor_cmd: t.trim() })} />
        <div className="hint">Used by "Open in editor" on a file. Empty: code.</div>
      </div>
    </section>
  );
}

/** "Move idle sessions to [login] [Move]": every open session that is idle and on another login. */
function MoveSessions({ profile }: { profile: Profile }) {
  const options = loginOptions(profile);
  const [to, setTo] = useState(options.find((o) => o.value === profile.account_default)?.value ?? options[0]?.value ?? "");
  const [busy, setBusy] = useState(false);
  const [lines, setLines] = useState<string[]>([]);
  if (!hasLoginChoice(profile)) return null;
  const move = async () => {
    setBusy(true);
    setLines(["Switching…"]);
    try {
      setLines(await api.sessionsSwitchAll(to));
    } catch (e) {
      setLines([]);
      useStore.getState().setError(api.errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="st-move">
      <div className="inline wrap st-actions">
        <label className="st-default">
          Move idle sessions to
          <select className="select select-sm" aria-label="Move idle sessions to" value={to} disabled={busy} onChange={(e) => setTo(e.target.value)}>
            {options.map((o) => (
              <option key={o.value || "standard"} value={o.value}>
                {o.label.replace(" (default)", "")}
              </option>
            ))}
          </select>
        </label>
        <Button size="sm" onClick={() => void move()} disabled={busy}>
          Move
        </Button>
      </div>
      <div className="hint st-hint">Sessions that are working are left alone. Each one is closed and reopened on that login with its conversation.</div>
      {lines.length > 0 && (
        <ul className="st-move-lines" role="status">
          {lines.map((l, i) => (
            <li key={i}>{l}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

const toRows = (p: Profile): LoginRow[] => p.accounts.map((a) => ({ ...a }));

export function LoginsSection() {
  const p = useProfileOrNull();
  const [rows, setRows] = useState<LoginRow[]>([]);
  const [def, setDef] = useState("");
  const [errors, setErrors] = useState<string[]>([]);
  const [saved, setSaved] = useState(false);
  const accountsKey = p ? JSON.stringify([p.profile.accounts, p.profile.account_default]) : "";

  // Follow the saved profile, but not while the table is being edited and unsaved.
  useEffect(() => {
    if (!p) return;
    setRows(toRows(p.profile));
    setDef(p.profile.account_default);
    setErrors([]);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [accountsKey]);

  if (!p) return null;

  const edit = (i: number, patch: Partial<LoginRow>) => {
    setSaved(false);
    setRows(rows.map((r, j) => (j === i ? { ...r, ...patch } : r)));
  };
  const save = async () => {
    const result = validateLogins(rows);
    setErrors(result.errors);
    if (result.errors.length) return;
    const ok = await p.update({ accounts: result.accounts, account_default: fixDefault(result.accounts, def) });
    setSaved(ok);
  };
  const names = rows.filter((r) => !rowIsEmpty(r) && r.name.trim()).map((r) => r.name.trim());

  return (
    <section className="settings-section">
      <h3>Claude logins</h3>
      <p className="small muted st-lead">Most people need none of this. Add a login only if you use more than one Claude account.</p>
      <div className="logins" role="table" aria-label="Claude logins">
        <div className="logins-row head" role="row">
          <span role="columnheader">Name</span>
          <span role="columnheader">Command</span>
          <span role="columnheader">Config folder</span>
          <span />
        </div>
        {rows.map((r, i) => (
          <div className="logins-row" role="row" key={i}>
            <input className="input input-sm" aria-label="Login name" placeholder="one" value={r.name} onChange={(e) => edit(i, { name: e.target.value })} />
            <input className="input input-sm" aria-label="Command" placeholder="claude" value={r.command} onChange={(e) => edit(i, { command: e.target.value })} />
            <input
              className="input input-sm"
              aria-label="Config folder"
              placeholder="C:/Users/sam/.claude-two"
              value={r.config_dir}
              onChange={(e) => edit(i, { config_dir: e.target.value })}
            />
            <button className="icon-btn" aria-label="Remove this login" title="Remove this login" onClick={() => (setSaved(false), setRows(rows.filter((_, j) => j !== i)))}>
              <Trash2 size={14} />
            </button>
          </div>
        ))}
      </div>
      <div className="inline wrap st-actions">
        <Button size="sm" onClick={() => (setSaved(false), setRows([...rows, { name: "", command: "", config_dir: "" }]))}>
          <Plus size={13} /> Add a login
        </Button>
        {names.length > 0 && (
          <label className="st-default">
            Default
            <select
              className="select select-sm"
              aria-label="Default login"
              value={fixDefault(names.map((name) => ({ name, command: "", config_dir: "" })), def)}
              onChange={(e) => (setSaved(false), setDef(e.target.value))}
            >
              <option value="">Standard login</option>
              {names.map((n) => (
                <option key={n} value={n}>
                  {n}
                </option>
              ))}
            </select>
          </label>
        )}
        <Button size="sm" variant="primary" onClick={() => void save()}>
          Save logins
        </Button>
        {saved && <span className="ok-text">Saved.</span>}
      </div>
      <div className="hint st-hint">Leave the command empty to use the claude command, and the config folder empty to use the default Claude folder.</div>
      <MoveSessions profile={p.profile} />
      {errors.length > 0 && (
        <div className="error" role="alert">
          {errors.map((e) => (
            <div key={e}>{e}</div>
          ))}
        </div>
      )}
    </section>
  );
}
