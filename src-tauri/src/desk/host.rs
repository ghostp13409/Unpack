//! One long-lived `claude` process per front desk. This file is the thin, untested layer that
//! starts the process and moves lines; everything it decides with lives in `launch`, `events` and `permission`.

use super::events::parse_line;
use super::launch::interrupt_line;
use super::{emit_event, emit_status, permission, store};
use crate::ai::claude_code;
use crate::models::now_iso;
use serde_json::json;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::AppHandle;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::ChildStdin;
use tokio::sync::{oneshot, Mutex as AsyncMutex};

/// How to start one process: all of it worked out beforehand, so no database is needed while it runs.
#[derive(Debug, Clone)]
pub struct Plan {
    pub exe: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
}

struct Proc {
    id: u64,
    stdin: AsyncMutex<ChildStdin>,
    kill: Mutex<Option<oneshot::Sender<()>>>,
    /// Owner turns written whose `result` has not come back yet.
    turns: AtomicUsize,
    pid: Option<u32>,
}

#[derive(Default)]
struct Inner {
    procs: Mutex<HashMap<String, Arc<Proc>>>,
    /// Desks whose process died in the middle of a turn, until their next send.
    failed: Mutex<HashSet<String>>,
    next_id: AtomicU64,
    /// Held for the whole of a send, so two sends at once can never start two processes or interleave their turns.
    sending: AsyncMutex<()>,
}

/// The processes of all open front desks. Cheap to clone; managed as Tauri state.
#[derive(Clone, Default)]
pub struct DeskHost(Arc<Inner>);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

const STDERR_KEPT: usize = 12;

impl DeskHost {
    fn proc(&self, desk_id: &str) -> Option<Arc<Proc>> {
        lock(&self.0.procs).get(desk_id).cloned()
    }

    pub fn has_process(&self, desk_id: &str) -> bool {
        self.proc(desk_id).is_some()
    }

    /// `idle`, `working` or `stopped` (its process died with an error and has not been started again).
    pub fn run_state(&self, desk_id: &str) -> &'static str {
        match self.proc(desk_id) {
            Some(p) if p.turns.load(Ordering::SeqCst) > 0 => "working",
            Some(_) => "idle",
            None if lock(&self.0.failed).contains(desk_id) => "stopped",
            None => "idle",
        }
    }

    /// Writes one owner turn, starting the process first when there is none (or it has died).
    pub async fn deliver(&self, app: &AppHandle, db_path: &std::path::Path, desk_id: &str, plan: Result<Plan, String>, line: &str) -> Result<(), String> {
        let mut last_error = String::new();
        for _ in 0..2 {
            let proc = match self.proc(desk_id) {
                Some(p) => p,
                None => {
                    let plan = plan.clone()?;
                    emit_status(app, desk_id, "starting", None);
                    lock(&self.0.failed).remove(desk_id);
                    self.start(app, db_path, desk_id, &plan)?
                }
            };
            proc.turns.fetch_add(1, Ordering::SeqCst);
            match write_line(&proc, line).await {
                Ok(()) => {
                    emit_status(app, desk_id, "working", None);
                    return Ok(());
                }
                Err(e) => {
                    proc.turns.fetch_sub(1, Ordering::SeqCst);
                    last_error = e;
                    self.remove(desk_id, proc.id);
                }
            }
        }
        Err(format!("Could not reach Claude Code: {last_error}"))
    }

    /// Take this before a send and keep it until the turn is written.
    pub async fn one_send_at_a_time(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.0.sending.lock().await
    }

    /// Ends every front desk process and whatever it started. Called as the app closes, when nothing async runs any more.
    pub fn kill_all(&self) {
        let pids: Vec<u32> = lock(&self.0.procs).values().filter_map(|p| p.pid).collect();
        for pid in pids {
            #[cfg(windows)]
            let mut kill = {
                use std::os::windows::process::CommandExt;
                let mut kill = std::process::Command::new("taskkill");
                kill.args(["/PID", &pid.to_string(), "/T", "/F"]).creation_flags(0x0800_0000); // no console window
                kill
            };
            #[cfg(not(windows))]
            let mut kill = {
                let mut kill = std::process::Command::new("/bin/kill");
                kill.args(["-KILL", "--", &format!("-{pid}")]); // the minus means the whole group
                kill
            };
            let _ = kill.stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
    }

    /// Asks the running turn to stop. Does nothing when no turn is running.
    pub async fn interrupt(&self, desk_id: &str) -> Result<(), String> {
        match self.proc(desk_id) {
            Some(p) if p.turns.load(Ordering::SeqCst) > 0 => write_line(&p, &interrupt_line(&uuid::Uuid::new_v4().to_string())).await,
            _ => Ok(()),
        }
    }

    /// Ends the process; the next send starts it again with `--resume`.
    pub fn kill(&self, desk_id: &str) {
        if let Some(p) = self.proc(desk_id)
            && let Some(tx) = lock(&p.kill).take()
        {
            let _ = tx.send(());
        }
    }

    fn remove(&self, desk_id: &str, proc_id: u64) {
        let mut procs = lock(&self.0.procs);
        if procs.get(desk_id).is_some_and(|p| p.id == proc_id) {
            procs.remove(desk_id);
        }
    }

    fn start(&self, app: &AppHandle, db_path: &std::path::Path, desk_id: &str, plan: &Plan) -> Result<Arc<Proc>, String> {
        let mut cmd = claude_code::command(&plan.exe);
        cmd.args(&plan.args).envs(plan.env.iter().cloned()).current_dir(&plan.cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // Its own process group, so that closing the app can end it together with whatever it started.
        #[cfg(unix)]
        cmd.process_group(0);
        let mut child = cmd.spawn().map_err(|e| format!("Could not start Claude Code: {e}"))?;
        let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(stdin), Some(stdout), Some(stderr)) = (stdin, stdout, stderr) else { return Err("Could not talk to Claude Code.".to_string()) };
        let (kill_tx, mut kill_rx) = oneshot::channel::<()>();
        let proc = Arc::new(Proc { id: self.0.next_id.fetch_add(1, Ordering::SeqCst), stdin: AsyncMutex::new(stdin), kill: Mutex::new(Some(kill_tx)), turns: AtomicUsize::new(0), pid: child.id() });
        lock(&self.0.procs).insert(desk_id.to_string(), proc.clone());

        let tail: Arc<Mutex<VecDeque<String>>> = Arc::default();
        let tail_writer = tail.clone();
        let stderr_task = tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let mut kept = lock(&tail_writer);
                kept.push_back(l);
                if kept.len() > STDERR_KEPT {
                    kept.pop_front();
                }
            }
        });

        let (host, app, db_path, desk_id, reader_proc) = (self.clone(), app.clone(), db_path.to_path_buf(), desk_id.to_string(), proc.clone());
        tauri::async_runtime::spawn(async move {
            let proc = reader_proc;
            let conn = crate::db::open(&db_path).map_err(|e| log::warn!("front desk reader: {e}")).ok();
            let mut lines = BufReader::new(stdout).lines();
            let mut killed = false;
            loop {
                tokio::select! {
                    line = lines.next_line() => match line {
                        Ok(Some(l)) => handle_line(&app, conn.as_ref(), &desk_id, &proc, &l),
                        _ => break,
                    },
                    _ = &mut kill_rx => {
                        killed = true;
                        let _ = child.kill().await;
                        break;
                    }
                }
            }
            let exit = child.wait().await;
            let _ = tokio::time::timeout(Duration::from_millis(500), stderr_task).await;
            let mid_turn = proc.turns.swap(0, Ordering::SeqCst) > 0;
            host.remove(&desk_id, proc.id);
            if let Some(conn) = conn.as_ref() {
                finish_requests(&app, conn, &desk_id);
            }
            if !killed && (mid_turn || exit.map(|s| !s.success()).unwrap_or(true)) {
                let said = lock(&tail).iter().cloned().collect::<Vec<_>>().join("\n");
                lock(&host.0.failed).insert(desk_id.clone());
                emit_status(&app, &desk_id, "error", Some(if said.is_empty() { "Claude Code stopped unexpectedly." } else { &said }));
            } else {
                emit_status(&app, &desk_id, "stopped", None);
            }
        });
        Ok(proc)
    }
}

async fn write_line(proc: &Proc, line: &str) -> Result<(), String> {
    let mut stdin = proc.stdin.lock().await;
    stdin.write_all(format!("{line}\n").as_bytes()).await.map_err(|e| e.to_string())?;
    stdin.flush().await.map_err(|e| e.to_string())
}

/// Stores and sends what one output line stands for.
fn handle_line(app: &AppHandle, conn: Option<&rusqlite::Connection>, desk_id: &str, proc: &Proc, line: &str) {
    // The conversation exists from the first line on; a run that dies before its first answer must still be resumed, not started twice.
    if let (true, Some(conn)) = (super::events::is_init(line), conn) {
        let _ = store::mark_started(conn, desk_id);
    }
    for m in parse_line(line) {
        let event = match (m.stored, conn) {
            (true, Some(conn)) => store::append_event(conn, desk_id, m.kind, &m.body),
            _ => Ok(store::DeskEvent { desk_id: desk_id.to_string(), seq: 0, kind: m.kind.to_string(), body: m.body.clone(), created_at: now_iso() }),
        };
        match event {
            Ok(ev) => emit_event(app, &ev),
            Err(e) => log::warn!("front desk event: {e}"),
        }
        if m.kind == "result" {
            if let Some(conn) = conn {
                let _ = store::mark_started(conn, desk_id);
            }
            // One turn runs at a time (a send while one runs is refused), so a result always means idle.
            proc.turns.store(0, Ordering::SeqCst);
            emit_status(app, desk_id, "idle", None);
        }
    }
}

/// Nothing can answer this desk's permission requests any more: say no to each and tell the screen.
pub fn finish_requests(app: &AppHandle, conn: &rusqlite::Connection, desk_id: &str) {
    for id in permission::deny_pending(conn, desk_id).unwrap_or_default() {
        if let Ok(ev) = store::append_event(conn, desk_id, "permission_done", &json!({"id": id, "decision": "deny"})) {
            emit_event(app, &ev);
        }
    }
}
