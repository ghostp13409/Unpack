import { useEffect, useState } from "react";

interface Props {
  value: string;
  /** Called with the new text when the box loses focus (or Enter, for a one-line box) and the text changed. */
  onCommit: (text: string) => void;
  multiline?: boolean;
  rows?: number;
  placeholder?: string;
  maxLength?: number;
  label: string;
  id?: string;
  autoFocus?: boolean;
}

/** A text box that follows its saved value and saves when you leave it. */
export function CommitText({ value, onCommit, multiline, rows = 3, placeholder, maxLength, label, id, autoFocus }: Props) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const commit = () => {
    if (text !== value) onCommit(text);
  };
  if (multiline) {
    return (
      <textarea
        id={id}
        className="textarea"
        rows={rows}
        value={text}
        placeholder={placeholder}
        maxLength={maxLength}
        aria-label={label}
        autoFocus={autoFocus}
        onChange={(e) => setText(e.target.value)}
        onBlur={commit}
      />
    );
  }
  return (
    <input
      id={id}
      className="input"
      value={text}
      placeholder={placeholder}
      maxLength={maxLength}
      aria-label={label}
      autoFocus={autoFocus}
      onChange={(e) => setText(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => e.key === "Enter" && (e.currentTarget as HTMLInputElement).blur()}
    />
  );
}
