//! Agent loop: stable prefix (the engine's cache stays valid), history only grows at the end, a brake on loops.
use crate::api::{Call, Pezzo, Reply, Server};
use crate::tools::{clip, schema, Box_};
use serde_json::{json, Value};

const SYSTEM: &str = "You work inside a folder using the tools. Look before you change things, make the smallest change that solves the task, then check it by running it. Commands run in /w without network. When the task is done, answer with a short summary and no tool call.";
/// Without the last sentence models waste minutes looking for a browser to check their pages.
pub fn system() -> &'static str {
    static S: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    S.get_or_init(|| if crate::verifica::chrome().is_some() { format!("{SYSTEM} Do not look for a browser or take screenshots: when you finish, the program itself opens the pages you changed in a real browser and tells you what is wrong.") } else { SYSTEM.into() })
}

#[derive(Default)]
pub struct Run { pub replies: Vec<Reply>, pub last: String, pub steps: usize, pub calls: usize, pub errors: usize, pub stop: String, pub compacted: usize }

/// What happens during a turn, for whoever shows it.
pub enum Ev<'a> { Pezzo(Pezzo<'a>), Chiama(&'a Call), Esito(&'a Call, &'a str), Passo(&'a Reply), Nota(&'a str), Guida(&'a str) }

/// `pensa`: reasoning cap for a demanding step (0 = no cap). `guida`: user messages that arrived while it works.
/// `permesso`: asked before writing or running; absent = free.
#[derive(Default)]
pub struct Limits<'a> { pub steps: usize, pub ctx: u64, pub secs: f64, pub pensa: u64, pub guida: Option<Guida>, pub permesso: Option<&'a dyn Fn(&Call) -> Permesso>, pub mcp: Option<&'a std::sync::Mutex<crate::mcp::Parco>> }
impl Limits<'_> {
    pub fn strumenti(&self) -> Value { let mut s = schema(); if let Some(x) = self.mcp.and_then(|m| m.lock().unwrap().schema()) { s.as_array_mut().unwrap().push(x); } s }
}
pub type Guida = std::sync::Arc<std::sync::Mutex<Vec<String>>>;
pub enum Permesso { Si, No(String) }

/// After a routine step that went well little reasoning is enough. The level stays the same: changing it would force a full re-read.
fn tetto(lim: &Limits, facile: bool) -> Value { if lim.pensa == 0 { json!({}) } else { json!({"reasoning_budget_tokens": if facile { (lim.pensa / 4).max(1024.min(lim.pensa)) } else { lim.pensa }}) } }
fn unisci(a: &Value, b: Value) -> Value { let mut a = a.clone(); if let (Some(x), Some(y)) = (a.as_object_mut(), b.as_object()) { for (k, v) in y { x.entry(k.clone()).or_insert(v.clone()); } } a }

const APPUNTI: &str = "Context is almost full. Do not call tools. Write the notes you need to continue from scratch, in the user's language, under 600 words: what was asked (exact requirements), what is done and in which files, what was tried and failed and why, what is left. Only facts you saw.";
/// Context full: the model writes its notes and restarts clean with the request and the notes.
pub fn riparti(sv: &Server, msgs: &mut Vec<Value>, tools: &Value, opts: &Value, show: &mut dyn FnMut(Ev)) -> Result<(), String> {
    let mut m = msgs.clone(); m.push(json!({"role": "user", "content": APPUNTI}));
    let r = sv.chat(&m, Some(tools), &unisci(opts, json!({"reasoning_budget_tokens": 1024, "max_tokens": 3000})), &mut |p| if let Pezzo::Pensiero(_) = p { show(Ev::Pezzo(p)) })?;
    if r.text.trim().is_empty() { return Err(tr!("contesto pieno e appunti vuoti", "context full and empty notes").into()); }
    let richieste: Vec<&str> = msgs.iter().filter(|x| x["role"] == "user").filter_map(|x| x["content"].as_str()).collect();
    let note = richieste.iter().rev().find_map(|t| t.find(crate::skill::SEGNO).map(|i| &t[i..])).unwrap_or(""); let richieste: Vec<&str> = richieste.iter().map(|t| crate::skill::stacca(t)).collect();
    let testo = format!("{}{note}\n\n[Notes from your earlier work on this, the files are already changed]\n{}", clip(&richieste.join("\n\n"), 6000), r.text.trim());
    let sys = msgs.first().filter(|x| x["role"] == "system").cloned();
    msgs.clear(); msgs.extend(sys); msgs.push(json!({"role": "user", "content": testo}));
    show(Ev::Nota(tr!("contesto quasi pieno: ha scritto gli appunti e riparte pulito", "context almost full: it wrote its notes and starts clean")));
    Ok(())
}

/// Shortens old results all at once: the cache is lost once instead of at every turn.
/// Reasoning is kept: some models copy turns with empty reasoning and stop thinking.
pub fn compact(m: &mut [Value], keep: usize) -> usize {
    let n = m.len().saturating_sub(keep);
    let mut k = 0;
    for x in m[..n].iter_mut().filter(|x| x["role"] == "tool") {
        let s = x["content"].as_str().unwrap_or("").to_string();
        if s.chars().count() > 240 { x["content"] = json!(clip(&s, 160)); k += 1; }
    }
    k
}

pub fn run(sv: &Server, bx: &Box_, msgs: &mut Vec<Value>, opts: &Value, lim: &Limits, show: &mut dyn FnMut(Ev)) -> Result<Run, String> {
    let (tools, mut o, mut seen) = (lim.strumenti(), Run::default(), std::collections::HashMap::<String, usize>::new());
    let t0 = std::time::Instant::now();
    let (mut facile, mut ripreso) = (false, false);
    loop {
        if o.steps >= lim.steps { o.stop = "limite di passi".into(); break; }
        if t0.elapsed().as_secs_f64() > lim.secs { o.stop = "limite di tempo".into(); break; }
        if let Some(g) = &lim.guida { for t in std::mem::take(&mut *g.lock().unwrap()) { show(Ev::Guida(&t)); aggiungi_utente(msgs, &t); } }
        let r = sv.chat(msgs, Some(&tools), &unisci(opts, tetto(lim, facile)), &mut |p| show(Ev::Pezzo(p)))?;
        show(Ev::Passo(&r));
        if r.finish == "interrotto" {
            if !r.text.trim().is_empty() { msgs.push(json!({"role": "assistant", "content": r.text})); }
            o.last = r.text.clone(); o.replies.push(r); o.stop = "interrotto".into(); break;
        }
        o.steps += 1;
        if r.finish == "ripetizione" { // a second chance, then stop
            o.last = r.text.clone(); o.replies.push(r);
            if ripreso { o.stop = "ciclo infinito".into(); break; }
            ripreso = true; show(Ev::Nota(tr!("si ripeteva: l'ho fermato e fatto ripartire", "it was repeating itself: stopped and restarted")));
            aggiungi_utente(msgs, "[You were repeating yourself and were stopped. Decide now with what you know: make one tool call or give the answer.]");
            continue;
        }
        let mut a = json!({"role": "assistant", "content": r.text});
        if !r.think.is_empty() { a["reasoning_content"] = json!(r.think); }
        if !r.calls.is_empty() {
            a["tool_calls"] = r.calls.iter().enumerate().map(|(i, c)| {
                let id = if c.id.is_empty() { format!("c{}_{i}", o.steps) } else { c.id.clone() };
                let args = if serde_json::from_str::<Value>(&c.args).is_ok_and(|v| v.is_object()) { c.args.clone() } else { let f = crate::api::fix_json(&c.args); if serde_json::from_str::<Value>(&f).is_ok_and(|v| v.is_object()) { f } else { "{}".into() } };
                json!({"id": id, "type": "function", "function": {"name": c.name, "arguments": args}})
            }).collect::<Vec<_>>().into();
        }
        msgs.push(a.clone());
        o.last = r.text.clone();
        let (used, cut) = (r.ptok + r.ctok, r.finish == "length");
        let calls = r.calls.clone();
        o.replies.push(r);
        if calls.is_empty() {
            if !cut && lim.guida.as_ref().is_some_and(|g| !g.lock().unwrap().is_empty()) { continue; } // the user wrote right now
            if cut { o.stop = "risposta tagliata".into(); } else if o.last.trim().is_empty() { o.stop = "risposta vuota".into(); } else { o.stop = "finito".into(); }
            break;
        }
        let mut looped = false;
        for (i, c) in calls.iter().enumerate() {
            o.calls += 1;
            show(Ev::Chiama(c));
            let fuori = lim.mcp.is_some_and(|m| m.lock().unwrap().mio(c));
            let chiede = fuori || matches!(c.name.as_str(), "write" | "edit" | "run");
            let mut out = if sv.ferma.tirata() { "error: interrupted by the user".into() } else {
                match lim.permesso.filter(|_| chiede).map(|f| f(c)) { Some(Permesso::No(p)) => format!("error: the user refused this action{}", if p.is_empty() { ". Ask what they want instead".into() } else { format!(": {p}") }), _ if fuori => lim.mcp.unwrap().lock().unwrap().chiama(c, &sv.ferma, bx.max_out), _ => bx.call(c) }
            };
            // same action and same result counts as spinning; if the result changes it does not
            let n = seen.entry(format!("{}|{}|{out}", c.name, c.args)).or_insert(0);
            *n += 1;
            facile = !out.starts_with("error") && !(c.name == "run" && !out.starts_with("exit 0")) && c.name != "read" && c.name != "search";
            if out.starts_with("error") { o.errors += 1; }
            if *n >= 3 { out.push_str("\n[same call, same result, 3 times: change approach or finish]"); }
            if *n >= 6 { looped = true; }
            show(Ev::Esito(c, &out));
            msgs.push(json!({"role": "tool", "tool_call_id": a["tool_calls"][i]["id"], "name": c.name, "content": out}));
        }
        if sv.ferma.tirata() { o.stop = "interrotto".into(); break; }
        if calls.iter().any(|c| c.name != "read" && c.name != "search" && c.name != "run") { seen.clear(); } // the file changed: running the tests again is normal
        if looped { o.stop = "ciclo infinito".into(); break; }
        if used > lim.ctx * 3 / 4 { o.compacted += 1; if o.compacted > 1 || compact(msgs, 6) == 0 { riparti(sv, msgs, &tools, opts, show)?; o.compacted = 0; seen.clear(); } }
    }
    Ok(o)
}

/// Adds a user message without ever putting two in a row.
pub fn aggiungi_utente(m: &mut Vec<Value>, t: &str) {
    match m.last_mut().filter(|u| u["role"] == "user") { Some(u) => { let s = format!("{}\n\n{t}", u["content"].as_str().unwrap_or("")); u["content"] = json!(s); } None => m.push(json!({"role": "user", "content": t})) }
}

#[cfg(test)]
mod t {
    use super::*;
    #[test] fn compatta_solo_i_vecchi() {
        let big = "x".repeat(1000);
        let mut m = vec![json!({"role":"system","content":"s"}), json!({"role":"assistant","reasoning_content":"r","content":""}), json!({"role":"tool","content":big}), json!({"role":"tool","content":big})];
        assert_eq!(compact(&mut m, 1), 1); assert_eq!(m[1]["reasoning_content"], "r");
        assert!(m[2]["content"].as_str().unwrap().len() < 260); assert_eq!(m[3]["content"].as_str().unwrap().len(), 1000); assert_eq!(m[0]["content"], "s");
    }
}
