import { Check, ChevronDown } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { hasLoginChoice, isCurrentLogin, loginName, loginOptions } from "../lib/profile";
import { useProfile } from "../store/useProfile";

interface Props {
  /** The login in use now ("" = the standard one). */
  current: string;
  /** Called with the chosen login ("" = the standard one). The caller shows what happened. */
  onPick: (account: string) => void | Promise<void>;
  disabled?: boolean;
  /** Words for the screen reader, e.g. "Login for this front desk". */
  label?: string;
}

/** A small "Account: b" chip. With more than one login set up it opens a menu to switch. */
export function AccountMenu({ current, onPick, disabled, label = "Login" }: Props) {
  const profile = useProfile((s) => s.profile);
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    const onDown = (e: MouseEvent) => {
      if (wrap.current && !wrap.current.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onDown);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousedown", onDown);
    };
  }, [open]);

  const text = `Account: ${loginName(current, profile)}`;
  // Nothing to choose between: just say which one it is.
  if (!profile || !hasLoginChoice(profile)) return current ? <span className="chip">{text}</span> : null;

  return (
    <span className="acct" ref={wrap}>
      <button className="chip acct-btn" onClick={() => setOpen((v) => !v)} disabled={disabled} aria-haspopup="menu" aria-expanded={open} aria-label={`${label}: ${loginName(current, profile)}`} title="Switch the login">
        {text}
        <ChevronDown size={11} />
      </button>
      {open && (
        <div className="menu acct-menu" role="menu" aria-label={label}>
          <div className="menu-title">Use this login</div>
          {loginOptions(profile).map((o) => (
            <button
              key={o.value || "standard"}
              role="menuitemradio"
              aria-checked={isCurrentLogin(o.value, current, profile)}
              onClick={() => {
                setOpen(false);
                if (!isCurrentLogin(o.value, current, profile)) void onPick(o.value);
              }}
            >
              <span className="acct-check">{isCurrentLogin(o.value, current, profile) && <Check size={12} />}</span>
              {o.label}
            </button>
          ))}
        </div>
      )}
    </span>
  );
}
