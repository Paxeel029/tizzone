//! The one model Tizzone is tuned for, and the server that runs it: any OpenAI-compatible one.
use crate::sessioni::{casa, dati};
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub type Rgb = (u8, u8, u8);

pub struct Modello {
    pub nome: &'static str, pub nota: (&'static str, &'static str),
    /// seconds a start usually takes (0 = unknown), only for the progress bar
    pub attesa: u32, pub ctx: u64,
    pub elemento: (&'static str, &'static str), pub colore: Rgb,
    pub opts: &'static str, pub livelli: &'static [&'static str],
}

/// Mistral always reasons, and for it "medium" is the same as "high".
pub const MODELLI: &[Modello] = &[
    Modello { nome: "Mistral 5 Nano", nota: ("95 miliardi di parametri, 7 attivi", "95B parameters, 7B active"), attesa: 40, ctx: 65536, elemento: ("sodio", "sodium"), colore: (240, 180, 76), opts: r#"{"temperature":1.0,"top_k":64}"#, livelli: &["low", "high", "max"] },
];

pub fn livello(l: &str) -> &'static str { match l { "none" => tr!("no", "off"), "low" => tr!("basso", "low"), "medium" => tr!("medio", "medium"), "max" => tr!("massimo", "max"), _ => tr!("alto", "high") } }

/// Reasoning tokens a demanding step may use.
pub fn tetto(l: &str) -> u64 { match l { "none" => 0, "low" => 2048, "medium" => 4096, "max" => 16384, _ => 8192 } }

/// `~/.config/tizzone/config.json`: {"server": "127.0.0.1:8080", "start": "command", "stop": "command", "model": "name", "context": 65536}. All optional.
pub fn conf(k: &str) -> Value { std::fs::read_to_string(casa().join(".config/tizzone/config.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).map(|v| v[k].clone()).unwrap_or(Value::Null) }
fn pulito(s: &str) -> String { s.trim().trim_start_matches("http://").trim_end_matches('/').trim_end_matches("/v1").to_string() }

/// The server: TIZZONE_SERVER, the configured one, or the first that answers on the usual local ports.
pub fn indirizzo() -> String {
    if let Some(s) = std::env::var("TIZZONE_SERVER").ok().or_else(|| conf("server").as_str().map(String::from)).filter(|s| !s.trim().is_empty()) { return pulito(&s); }
    static TROVATO: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    let mut t = TROVATO.lock().unwrap();
    if t.is_none() { *t = [8080, 8090, 8000, 1234].iter().map(|p| format!("127.0.0.1:{p}")).find(|a| crate::api::get(a, "/v1/models").is_ok_and(|v| v["data"].is_array())); }
    t.clone().unwrap_or("127.0.0.1:8080".into())
}

pub fn nomi() -> Vec<String> { crate::api::get(&indirizzo(), "/v1/models").ok().and_then(|v| Some(v["data"].as_array()?.iter().filter_map(|m| m["id"].as_str().map(String::from)).collect())).unwrap_or_default() }
/// The configured name, else the server's Mistral, else its first model.
pub fn nome_sul_server() -> String {
    if let Some(m) = conf("model").as_str().filter(|m| !m.is_empty()) { return m.into(); }
    let v = nomi(); v.iter().find(|n| n.to_lowercase().contains("mistral")).or(v.first()).cloned().unwrap_or("local".into())
}

fn comando(k: &str) -> Option<String> { conf(k).as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from) }
fn registro() -> PathBuf { dati().join("server.log") }
fn pid() -> PathBuf { dati().join("server.pid") }
/// When a process started: after a reboot the same number may belong to someone else.
fn nato(p: &str) -> Option<String> { let s = std::fs::read_to_string(format!("/proc/{p}/stat")).ok()?; s.rsplit(')').next()?.split_whitespace().nth(19).map(String::from) }
/// The process group we started, if it is still that one.
fn mio() -> Option<String> { let s = std::fs::read_to_string(pid()).ok()?; let (p, n) = s.trim().split_once(' ')?; (nato(p).as_deref() == Some(n)).then(|| p.to_string()) }

/// Runs `tizzone _start` in its own process group: closing the terminal does not stop the model.
pub fn accendi(_: &Modello) -> std::io::Result<Child> {
    use std::os::unix::process::CommandExt;
    Command::new(std::env::current_exe()?).arg("_start").stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped()).process_group(0).spawn()
}

/// Starts the configured command and waits until the server answers.
pub fn avvia() -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let mut k = None;
    match stato() { Stato::Pronto => return Ok(()), Stato::Carica => {} Stato::Spento => {
        let c = comando("start").ok_or_else(|| tr!(
            "Nessun modello risponde su {}.\n\nAccendi un server compatibile con OpenAI e riprova con /modello, oppure fallo accendere a Tizzone scrivendo in ~/.config/tizzone/config.json:\n{}",
            "No model answers on {}.\n\nStart any OpenAI-compatible server and try /model again, or let Tizzone start it by writing in ~/.config/tizzone/config.json:\n{}",
            indirizzo(), r#"{"server": "127.0.0.1:8080", "start": "your command"}"#))?;
        let f = std::fs::File::create(registro()).map_err(|e| e.to_string())?; let g = f.try_clone().map_err(|e| e.to_string())?;
        k = Some(Command::new("sh").args(["-c", &c]).stdin(Stdio::null()).stdout(f).stderr(g).process_group(0).spawn().map_err(|e| e.to_string())?);
        let p = k.as_ref().unwrap().id().to_string(); std::fs::write(pid(), format!("{p} {}", nato(&p).unwrap_or_default())).ok();
    } }
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(900) {
        if acceso().is_some() { return Ok(()); }
        // a launcher may exit after putting the server in the background: only a failure is final
        if let Some(Ok(Some(s))) = k.as_mut().map(|k| k.try_wait()) { if !s.success() { std::fs::remove_file(pid()).ok(); let l = std::fs::read_to_string(registro()).unwrap_or_default(); let r: Vec<&str> = l.lines().collect(); return Err(r[r.len().saturating_sub(12)..].join("\n")); } }
        std::thread::sleep(Duration::from_millis(400));
    }
    Err(tr!("il server non ha risposto entro 15 minuti", "the server did not answer within 15 minutes").into())
}

pub fn spegni() -> Result<(), String> {
    let o = if let Some(c) = comando("stop") { Command::new("sh").args(["-c", &c]).output() } else if let Some(p) = mio() { Command::new("kill").args(["-TERM", "--", &format!("-{p}")]).output() }
        else { return Err(tr!("non l'ho acceso io e in config.json non c'è un comando \"stop\"", "Tizzone did not start it and config.json has no \"stop\" command").into()) }.map_err(|e| e.to_string())?;
    std::fs::remove_file(pid()).ok();
    if !o.status.success() { return Err(String::from_utf8_lossy(&o.stderr).trim().to_string()); }
    for _ in 0..50 { if stato() == Stato::Spento { return Ok(()); } std::thread::sleep(Duration::from_millis(200)); }
    Err(tr!("il server risponde ancora", "the server still answers").into())
}

#[derive(PartialEq)]
enum Stato { Spento, Carica, Pronto }
/// Many servers answer while they are still loading: /health tells, where it exists.
fn stato() -> Stato {
    let a = indirizzo(); let h = crate::api::get(&a, "/health");
    if h.as_ref().is_err_and(|e| e == "HTTP 503") || h.is_ok_and(|v| v["loaded"] == false || v["loading"] == true || v["status"].as_str().is_some_and(|s| s.contains("loading"))) { return Stato::Carica; }
    if crate::api::get(&a, "/v1/models").is_ok() { Stato::Pronto } else { Stato::Spento }
}
/// Index of the running model, if a server is ready to answer.
pub fn acceso() -> Option<usize> { (stato() == Stato::Pronto).then_some(0) }

#[cfg(test)]
mod t {
    use super::*;
    #[test] fn indirizzi() { for x in ["http://127.0.0.1:8080/v1/", "127.0.0.1:8080", " http://127.0.0.1:8080/v1"] { assert_eq!(pulito(x), "127.0.0.1:8080"); } }
    #[test] fn processo_giusto() { let p = std::process::id().to_string(); assert!(nato(&p).unwrap().parse::<u64>().unwrap() > 0); assert_eq!(nato("999999999"), None); }
}
