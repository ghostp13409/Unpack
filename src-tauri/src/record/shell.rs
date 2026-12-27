//! How a script is started in a terminal tab: PowerShell on Windows, the person's zsh or bash elsewhere.
//! Both are compiled everywhere, so the Mac side can be tested on any machine.

use base64::Engine;

/// The shell a new terminal tab runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shell {
    PowerShell,
    /// The full path of zsh or bash.
    Posix(String),
}

/// Printed once Claude Code has closed, so that switching logins can tell the shell is waiting whatever its prompt looks like.
pub const CLOSED_MARK: &str = "[unpack] Claude Code has closed.";
/// The command that prints it. In two parts, so the typed command never reads as the mark itself.
pub const PRINT_CLOSED: &str = "printf '%s %s\\n' '[unpack]' 'Claude Code has closed.'";

impl Shell {
    /// The shell of this computer.
    pub fn here() -> Shell {
        if cfg!(windows) { Shell::PowerShell } else { Shell::Posix(posix_shell(std::env::var("SHELL").ok().as_deref())) }
    }

    /// A shell that runs `script` and stays open. The script travels encoded, so no shell on the way re-reads its quotes.
    pub fn run_and_stay(&self, script: &str) -> Vec<String> {
        match self {
            Shell::PowerShell => {
                let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
                ["powershell", "-NoLogo", "-NoExit", "-EncodedCommand"].into_iter().map(String::from).chain([encode(&utf16)]).collect()
            }
            // A login and interactive shell, so PATH, aliases and functions are the person's own.
            Shell::Posix(shell) => {
                let whole = format!("{script}\nexec {} -i", sh_quote(shell));
                let run = format!("eval \"$(printf %s {} | base64 --decode)\"", encode(whole.as_bytes()));
                vec![shell.clone(), "-l".to_string(), "-i".to_string(), "-c".to_string(), run]
            }
        }
    }

    /// A shell with nothing to run, for the owner to type in.
    pub fn plain(&self) -> Vec<String> {
        match self {
            Shell::PowerShell => ["powershell", "-NoLogo"].map(String::from).to_vec(),
            Shell::Posix(shell) => vec![shell.clone(), "-l".to_string(), "-i".to_string()],
        }
    }
}

fn encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The person's shell when it is zsh or bash, else zsh: others (fish, nushell) would not read the script.
pub fn posix_shell(shell_var: Option<&str>) -> String {
    match shell_var.map(str::trim) {
        Some(s) if s.starts_with('/') && matches!(s.rsplit('/').next(), Some("zsh" | "bash")) => s.to_string(),
        _ => "/bin/zsh".to_string(),
    }
}

/// One word of a POSIX shell: nothing inside single quotes is read, and a single quote is closed, escaped and opened again.
pub fn sh_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// `export NAME='value'; `
pub fn export(name: &str, value: &str) -> String {
    format!("export {name}={}; ", sh_quote(value))
}

/// Puts a folder first on PATH.
pub fn path_first(folder: &str) -> String {
    format!("export PATH={}:\"$PATH\"; ", sh_quote(folder))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoded(argv: &[String]) -> String {
        let b64 = argv[4].strip_prefix("eval \"$(printf %s ").and_then(|r| r.strip_suffix(" | base64 --decode)\"")).expect("the encoded form");
        assert!(b64.chars().all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c)), "nothing in it for any shell to re-read: {b64}");
        String::from_utf8(base64::engine::general_purpose::STANDARD.decode(b64).unwrap()).unwrap()
    }

    #[test]
    fn a_posix_word_survives_quotes_newlines_and_expansions() {
        assert_eq!(sh_quote("Sam's `id` $(pwd) \"x\"\nnext\\"), "'Sam'\\''s `id` $(pwd) \"x\"\nnext\\'");
        assert_eq!(sh_quote(""), "''");
    }

    #[test]
    fn the_posix_shell_is_the_persons_zsh_or_bash() {
        assert_eq!(posix_shell(Some("/bin/bash")), "/bin/bash");
        assert_eq!(posix_shell(Some("/opt/homebrew/bin/zsh")), "/opt/homebrew/bin/zsh");
        for other in [None, Some(""), Some("/opt/homebrew/bin/fish"), Some("zsh")] {
            assert_eq!(posix_shell(other), "/bin/zsh", "{other:?}");
        }
    }

    #[test]
    fn a_posix_tab_runs_the_script_and_stays_open() {
        let shell = Shell::Posix("/bin/zsh".to_string());
        let argv = shell.run_and_stay("echo 'hi'");
        assert_eq!(argv[..4], ["/bin/zsh", "-l", "-i", "-c"]);
        assert_eq!(decoded(&argv), "echo 'hi'\nexec '/bin/zsh' -i");
        assert_eq!(shell.plain(), ["/bin/zsh", "-l", "-i"]);
        assert_eq!(Shell::PowerShell.plain(), ["powershell", "-NoLogo"]);
    }
}
