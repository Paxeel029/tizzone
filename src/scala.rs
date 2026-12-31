//! The ladder: direct, fixed with the error at hand, restarted from scratch, reviewed by fresh eyes, split into tasks.
//! It climbs only when the check says it is broken. Every role is the same model with a clean context, one at a time.
use crate::agent::{self, aggiungi_utente, Ev, Limits};
use crate::api::{Pezzo, Server};
use crate::tools::{clip, Box_, Provvisoria};
use crate::verifica::{self, Esito};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub struct Gradini { pub controllo: bool, pub correzioni: usize, pub ripartenza: bool, pub revisore: bool, pub squadra: bool }
impl Gradini {
    pub fn tutti() -> Self { Gradini { controllo: true, correzioni: 3, ripartenza: true, revisore: true, squadra: true } }
    /// "check,fix,restart,review,squad"
    pub fn leggi(s: &str) -> Self { let h = |x: &str| s.split(',').any(|y| y.trim() == x); Gradini { controllo: ["check", "fix", "restart", "review", "squad"].iter().any(|x| h(x)), correzioni: if h("fix") { 3 } else { 0 }, ripartenza: h("restart"), revisore: h("review"), squadra: h("squad") } }
}

/// What an outside viewer needs: notes, checks and important warnings (`forte` = also a notification).
pub enum Tappa<'a> { Agente(Ev<'a>), Controllo(&'a Esito), Avviso { testo: String, forte: bool } }

pub struct Lavoro<'a> {
    pub sv: &'a Server, pub bx: &'a Box_, pub lim: Limits<'a>, pub gradini: Gradini,
    pub richiesta: String,
    /// the files changed since the work began
    pub cambiati: &'a dyn Fn() -> Vec<String>,
}

pub struct Fine { pub stop: String, pub gradino: u8, pub esito: Option<Esito>, pub passi: usize, pub tok: u64 }

const REVISORE: &str = "You are a strict independent reviewer. You did not write this work and you cannot change it: files are read-only, work in /tmp, which keeps its content between commands. You cannot see images: never analyse pictures or pixels, how it looks is not your job.\n1. BEFORE opening the author's files, turn every sentence of the request into concrete cases with the exact expected result, including the ones authors forget: empty, limits, wrong input, order, repetition, things that must stay unchanged. If it is code, write them as a test script in /tmp.\n2. Then run them against the work.\n3. Every difference from the request is a problem, even a small one. Do not talk yourself out of it: if the work changes something nobody asked to change, or your expected result and the real one differ, report it. Drop a case only if your own expectation contradicts the request.\nReport only what you demonstrated with an output or an exact line. No style opinions, no extras that were not requested. Finish with exactly one of these:\nVERDICT: OK\nor\nVERDICT: PROBLEMS\n- problem: input, expected, got";
const GIUDICE: &str = "You are an independent judge. You did not do this work and cannot change it: files are read-only, copy to /tmp to experiment (it keeps its content). You cannot see images: judge them from the source, never from pixels. For EACH condition decide if it is true now, proving it with a command output or an exact line you read. What you did not verify counts as NO. Judge only the listed conditions.\nFinish with one line per condition:\n- YES: condition, proof\n- NO: condition, what is missing\nand then exactly one last line: VERDICT: REACHED or VERDICT: NOT REACHED";
const CAPO: &str = "You manage one worker who solves a task that already failed several times. You decide the next single piece of work; you never write code. The CHECK RESULT comes from really running the work: treat it as the truth. If the same thing keeps failing, do not polish it: choose a DIFFERENT approach. Answer with exactly these sections and nothing else:\n### PLAN\n<3-6 sentences>\n### NEXT\n<the one task to do now, concrete, with the files involved>";
const OPERAIO: &str = "\n\nYou are doing one piece of a larger job, with fresh eyes. Do YOUR TASK only, then check it by running it. If your task asks for a different approach, write it fresh instead of patching. End your answer with a section that starts with the line '### NOTES' holding the complete updated notes for whoever comes next: what works, what was tried and failed and why, what is left. Rewrite the notes, do not append; under 400 words.";

pub fn sezione(t: &str, nome: &str) -> String {
    let mut o = vec![]; let mut dentro = false;
    for l in t.lines() {
        let s = l.trim(); let testa = s.trim_start_matches('#').trim().trim_matches('*').trim_end_matches(':');
        if s.starts_with('#') || s.starts_with("**") { if testa.eq_ignore_ascii_case(nome) { dentro = true; continue; } if dentro && s.starts_with("###") { break; } }
        if dentro { o.push(l); }
    }
    o.join("\n").trim().to_string()
}

fn problemi(e: &Esito) -> String { let mut s = e.problemi.iter().map(|p| format!("- {p}")).collect::<Vec<_>>().join("\n"); if !e.difetti.is_empty() { s.push_str(&format!("\n(minor: {})", e.difetti.join("; "))); } s }

impl Lavoro<'_> {
    fn lim(&self) -> Limits<'_> { Limits { steps: self.lim.steps, ctx: self.lim.ctx, secs: self.lim.secs, pensa: self.lim.pensa, guida: self.lim.guida.clone(), permesso: self.lim.permesso, mcp: self.lim.mcp } }

    /// `m` is the conversation, already with instructions and request. At the end it holds the one to continue from.
    pub fn vai(&self, m: &mut Vec<Value>, dire: &mut dyn FnMut(Tappa)) -> Result<Fine, String> {
        let t0 = Instant::now(); let mut battito = Instant::now();
        let mut f = Fine { stop: String::new(), gradino: 1, esito: None, passi: 0, tok: 0 };
        let g = self.gradini;
        let interrotto = |s: &str| s == "interrotto";
        // one agent run and then the check
        let giro = |m: &mut Vec<Value>, f: &mut Fine, dire: &mut dyn FnMut(Tappa)| -> Result<Option<Esito>, String> {
            let r = agent::run(self.sv, self.bx, m, &json!({}), &self.lim(), &mut |e| dire(Tappa::Agente(e)))?;
            f.passi += r.steps; f.tok += r.replies.iter().map(|x| x.ctok).sum::<u64>(); f.stop = r.stop;
            if self.sv.ferma.tirata() { f.stop = "interrotto".into(); }
            if interrotto(&f.stop) || !g.controllo { return Ok(None); }
            let c = (self.cambiati)();
            let mut e = if c.is_empty() { Esito::default() } else { verifica::prova(self.bx, &c, &self.richiesta) };
            if self.sv.ferma.tirata() { f.stop = "interrotto".into(); return Ok(None); }
            // it got stuck: even if the files look fine the work is not finished
            if f.stop != "finito" && !e.rotto() { e.problemi.push(match f.stop.as_str() { "risposta vuota" => "you stopped without finishing or answering", "risposta tagliata" => "your last answer was cut off before the end", _ => "you ran out of steps going around in circles; the work is not finished" }.into()); }
            if !c.is_empty() || e.rotto() { dire(Tappa::Controllo(&e)); }
            Ok(Some(e))
        };
        let mut e = match giro(m, &mut f, dire)? { Some(e) => e, None => return Ok(f) };
        // small safe things to fix: only once, then it goes on anyway
        if !e.rotto() && !e.ritocchi.is_empty() && g.correzioni > 0 {
            aggiungi_utente(m, &format!("[Automatic check, not a person] It works, but fix this if it is not intended:\n- {}", e.ritocchi.join("\n- ")));
            e = match giro(m, &mut f, dire)? { Some(e) => e, None => return Ok(f) };
        }
        // 2. fix, with the error at hand
        let corregge = |m: &mut Vec<Value>, mut e: Esito, n: usize, f: &mut Fine, dire: &mut dyn FnMut(Tappa)| -> Result<Option<Esito>, String> {
            let mut uguali = 0;
            for _ in 0..n {
                if !e.rotto() { break; }
                let prima = e.firma();
                aggiungi_utente(m, &format!("[Automatic check, not a person] Your work was really run and it does not work:\n{}\nFind the cause, fix it with the smallest change, then run it yourself.", problemi(&e)));
                e = match giro(m, f, dire)? { Some(x) => x, None => return Ok(None) };
                if e.rotto() && e.firma() == prima { uguali += 1; if uguali == 2 { break; } } else { uguali = 0; }
            }
            Ok(Some(e))
        };
        if e.rotto() && g.correzioni > 0 { f.gradino = 2; e = match corregge(m, e, g.correzioni, &mut f, dire)? { Some(e) => e, None => return Ok(f) }; }
        // 3. from scratch, with the notes
        if e.rotto() && g.ripartenza {
            f.gradino = 3; dire(Tappa::Avviso { testo: tr!("le correzioni non bastano: ricomincia da capo, con gli appunti di cosa non ha funzionato", "the fixes are not enough: starting over, with notes on what did not work").into(), forte: true });
            agent::riparti(self.sv, m, &self.lim.strumenti(), &json!({}), &mut |x| if let Ev::Pezzo(_) = x { dire(Tappa::Agente(x)) })?;
            aggiungi_utente(m, &format!("[Automatic check] Still broken:\n{}\nThe previous approach did not get there. Read the files again with fresh eyes and take a different approach if the notes say this one failed.", problemi(&e)));
            e = match giro(m, &mut f, dire)? { Some(e) => e, None => return Ok(f) };
            e = match corregge(m, e, 2, &mut f, dire)? { Some(e) => e, None => return Ok(f) };
        }
        // 4. fresh eyes, only on work that changed files and looks fine
        if !e.rotto() && g.revisore && !(self.cambiati)().is_empty() {
            if let Some(p) = self.rivedi(&mut f, dire)? {
                f.gradino = f.gradino.max(4);
                aggiungi_utente(m, &format!("[Independent review, not a person] Someone tested your work and found these problems. Check each one; fix those that are real, ignore the others and say why:\n{p}"));
                e = match giro(m, &mut f, dire)? { Some(e) => e, None => return Ok(f) };
                e = match corregge(m, e, g.correzioni, &mut f, dire)? { Some(e) => e, None => return Ok(f) };
            }
            else { dire(Tappa::Avviso { testo: tr!("riletto: nessun problema trovato", "reviewed: no problem found").into(), forte: false }); }
            if self.sv.ferma.tirata() { f.stop = "interrotto".into(); return Ok(f); }
        }
        // 5. squad: a plan, one task at a time, rewritten notes
        if e.rotto() && g.squadra {
            f.gradino = 5; dire(Tappa::Avviso { testo: tr!("ancora non va: lo divide in compiti e li affronta uno alla volta. Può volerci molto, ti avviso io", "still failing: splitting it into tasks, one at a time. This can take long, you will be notified").into(), forte: true });
            let (mut note, mut ultimo, mut fermi) = (String::from("(none yet)"), String::new(), 0);
            for n in 1.. {
                if battito.elapsed() > Duration::from_secs(900) { battito = Instant::now(); dire(Tappa::Avviso { testo: tr!("ci lavora da {} minuti, giro {n}. Adesso il problema è: {}", "working on it for {} minutes, round {n}. The problem now: {}", t0.elapsed().as_secs() / 60, verifica::ita(&e.problemi[0])), forte: true }); }
                let r = self.sv.chat(&[json!({"role": "system", "content": CAPO}), json!({"role": "user", "content": format!("REQUEST:\n{}\n\nFILES CHANGED: {}\n\nNOTES:\n{note}\n\nLAST TASK: {}\n\nCHECK RESULT: FAILED\n{}", self.richiesta, (self.cambiati)().join(", "), if ultimo.is_empty() { "(none)" } else { &ultimo }, problemi(&e))})], None, &json!({"reasoning_budget_tokens": self.lim.pensa.max(1024), "max_tokens": 16000}), &mut |p| if let Pezzo::Pensiero(_) = p { dire(Tappa::Agente(Ev::Pezzo(p))) })?;
                f.tok += r.ctok; if self.sv.ferma.tirata() { f.stop = "interrotto".into(); return Ok(f); }
                let compito = Some(sezione(&r.text, "NEXT")).filter(|x| !x.is_empty()).unwrap_or_else(|| clip(r.text.trim(), 1500));
                if compito.is_empty() || compito.eq_ignore_ascii_case(&ultimo) { break; }
                dire(Tappa::Avviso { testo: tr!("compito {n}: {}", "task {n}: {}", compito.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(180).collect::<String>()), forte: false });
                let sys = m.first().filter(|x| x["role"] == "system").and_then(|x| x["content"].as_str()).unwrap_or(agent::system());
                let mut o = vec![json!({"role": "system", "content": format!("{sys}{OPERAIO}")}), json!({"role": "user", "content": format!("REQUEST (the whole job):\n{}\n\nPLAN:\n{}\n\nNOTES:\n{note}\n\nCHECK RESULT:\n{}\n\nYOUR TASK: {compito}", self.richiesta, sezione(&r.text, "PLAN"), problemi(&e))})];
                let prima = e.firma();
                e = match giro(&mut o, &mut f, dire)? { Some(e) => e, None => return Ok(f) };
                let u = o.iter().rev().find(|x| x["role"] == "assistant").and_then(|x| x["content"].as_str()).unwrap_or("").to_string();
                note = clip(&Some(sezione(&u, "NOTES")).filter(|x| !x.is_empty()).unwrap_or(u), 4000); ultimo = compito;
                if !e.rotto() { break; }
                fermi = if e.firma() == prima { fermi + 1 } else { 0 };
                if fermi >= 3 { break; }
            }
            if m.last().is_some_and(|x| x["role"] == "user") { m.pop(); }
            aggiungi_utente(m, "[The work continued in separate sessions]"); m.push(json!({"role": "assistant", "content": format!("Notes from that work:\n{note}")}));
        }
        if e.rotto() { f.stop = "non riuscito".into(); } else if f.stop != "interrotto" { f.stop = "finito".into(); }
        if f.gradino >= 3 { dire(Tappa::Avviso { testo: if e.rotto() { tr!("mi fermo: non migliora più. Resta questo: {}", "stopping: no more progress. Still open: {}", verifica::ita(&e.problemi[0])) } else { tr!("ce l'ha fatta, in {}", "done, in {}", minuti(t0)) }, forte: true }); }
        f.esito = Some(e); Ok(f)
    }

    /// `/goal`: first decides how to tell it is reached, then works until a judge with fresh eyes says yes.
    pub fn obiettivo(&self, m: &mut Vec<Value>, goal: &str, dire: &mut dyn FnMut(Tappa)) -> Result<Fine, String> {
        let r = self.sv.chat(&[json!({"role": "user", "content": format!("GOAL:\n{goal}\n\nList the 3 to 7 conditions that prove this goal is fully reached. Each must be checkable by reading files or running a command, and must come from the goal: do not invent requirements. In the language of the goal. One per line starting with '- ', nothing else.")})], None, &json!({"reasoning_budget_tokens": 2048, "max_tokens": 4000}), &mut |p| if let Pezzo::Pensiero(_) = p { dire(Tappa::Agente(Ev::Pezzo(p))) })?;
        let mut tot = Fine { stop: "interrotto".into(), gradino: 1, esito: None, passi: 0, tok: r.ctok };
        if self.sv.ferma.tirata() { return Ok(tot); }
        let criteri = r.text.lines().filter_map(|l| l.trim().strip_prefix("- ")).take(7).map(|l| format!("- {}", l.trim())).collect::<Vec<_>>().join("\n");
        let criteri = if criteri.is_empty() { format!("- {goal}") } else { criteri };
        dire(Tappa::Avviso { testo: tr!("**Obiettivo raggiunto quando:**\n{criteri}", "**The goal is reached when:**\n{criteri}",), forte: false });
        aggiungi_utente(m, &format!("[The goal is reached only when all of these are true]\n{criteri}\nWork until they are. Do not ask for confirmation."));
        let (t0, mut battito, mut prima, mut fermi) = (Instant::now(), Instant::now(), String::new(), 0);
        for n in 1.. {
            let f = self.vai(m, dire)?; tot.passi += f.passi; tot.tok += f.tok; tot.gradino = tot.gradino.max(f.gradino); tot.stop = f.stop;
            if tot.stop == "interrotto" { return Ok(tot); }
            let rotto = f.esito.as_ref().filter(|e| e.rotto()).map(problemi); tot.esito = f.esito;
            let manca = match self.giudica(goal, &criteri, &mut tot, dire)? { None if rotto.is_none() => { tot.stop = "finito".into(); dire(Tappa::Avviso { testo: tr!("obiettivo raggiunto in {}, {n} {}", "goal reached in {}, {n} {}", minuti(t0), if n == 1 { tr!("giro", "round") } else { tr!("giri", "rounds") }), forte: true }); return Ok(tot); } g => [g, rotto].into_iter().flatten().collect::<Vec<_>>().join("\n") };
            if self.sv.ferma.tirata() { tot.stop = "interrotto".into(); return Ok(tot); }
            let firma: String = manca.chars().filter(|c| c.is_alphabetic()).take(200).collect();
            fermi = if firma == prima { fermi + 1 } else { 0 }; prima = firma;
            let riga = manca.lines().next().unwrap_or("").trim_start_matches("- ").to_string();
            if fermi >= 2 || n >= 25 { tot.stop = "non riuscito".into(); dire(Tappa::Avviso { testo: tr!("mi fermo dopo {n} giri: non fa più progressi. Manca ancora: {riga}", "stopping after {n} rounds: no more progress. Still missing: {riga}",), forte: true }); return Ok(tot); }
            dire(Tappa::Avviso { testo: tr!("non ancora: {riga}", "not yet: {riga}",), forte: battito.elapsed() > Duration::from_secs(900) });
            if battito.elapsed() > Duration::from_secs(900) { battito = Instant::now(); }
            aggiungi_utente(m, &format!("[Goal check by an independent reviewer, not a person] Not reached yet:\n{manca}\nGo on. If something keeps failing, change approach."));
        }
        Ok(tot)
    }
    /// None = reached; otherwise what is missing, with the proof.
    fn giudica(&self, goal: &str, criteri: &str, f: &mut Fine, dire: &mut dyn FnMut(Tappa)) -> Result<Option<String>, String> {
        dire(Tappa::Avviso { testo: tr!("controlla se l'obiettivo è raggiunto", "checking whether the goal is reached").into(), forte: false });
        let t = self.occhi_nuovi(GIUDICE, &format!("GOAL:\n{goal}\n\nCONDITIONS:\n{criteri}\n\nFILES CHANGED: {}", (self.cambiati)().join(", ")), f, dire)?;
        let Some(k) = t.rfind("VERDICT:") else { return Ok(Some("- the reviewer could not confirm the conditions: show clear evidence that each one is true".into())) };
        if !t[k..].to_uppercase().contains("NOT") { return Ok(None); }
        let no: Vec<&str> = t[..k].lines().chain(t[k..].lines().skip(1)).filter(|l| l.contains("NO:") || l.contains("NO -") || l.contains("**NO**")).collect();
        Ok(Some(clip(&if no.is_empty() { t[..k].trim().to_string() } else { no.join("\n") }, 2500)))
    }

    /// The same model with a clean context and read-only files.
    fn occhi_nuovi(&self, chi: &str, cosa: &str, f: &mut Fine, dire: &mut dyn FnMut(Tappa)) -> Result<String, String> {
        let tmp = Provvisoria::nuova();
        let bx = Box_ { root: self.bx.root.clone(), net: false, timeout: 60, max_out: 6000, ferma: self.sv.ferma.clone(), sola_lettura: true, tmp: tmp.as_ref().map(|t| t.0.clone()) };
        let mut m = vec![json!({"role": "system", "content": chi}), json!({"role": "user", "content": cosa})];
        // it reads and runs alone, read-only: no need to ask for permission here
        let r = agent::run(self.sv, &bx, &mut m, &json!({}), &Limits { steps: 14, ctx: self.lim.ctx, secs: 600.0, pensa: self.lim.pensa / 2, ..Default::default() }, &mut |e| match e { Ev::Pezzo(Pezzo::Testo(_)) => {} e => dire(Tappa::Agente(e)) })?;
        f.passi += r.steps; f.tok += r.replies.iter().map(|x| x.ctok).sum::<u64>();
        Ok(r.last)
    }
    /// Some(proven problems) or None if it is fine.
    fn rivedi(&self, f: &mut Fine, dire: &mut dyn FnMut(Tappa)) -> Result<Option<String>, String> {
        dire(Tappa::Avviso { testo: tr!("lo rilegge con occhi nuovi", "reviewing it with fresh eyes").into(), forte: false });
        let t = self.occhi_nuovi(REVISORE, &format!("REQUEST GIVEN TO THE AUTHOR:\n{}\n\nFILES THE AUTHOR CHANGED: {}\n\nReview it.", self.richiesta, (self.cambiati)().join(", ")), f, dire)?;
        let k = t.rfind("VERDICT:");
        Ok(k.map(|k| t[k + 8..].trim().to_string()).filter(|v| v.to_uppercase().starts_with("PROBLEM") && v.lines().count() > 1).map(|v| clip(v.split_once('\n').map(|x| x.1).unwrap_or(&v), 3000)))
    }
}

fn minuti(t: Instant) -> String { match (t.elapsed().as_secs() + 30) / 60 { 0 => tr!("meno di un minuto", "under a minute").into(), 1 => tr!("un minuto", "one minute").into(), n => tr!("{n} minuti", "{n} minutes",) } }

/// Desktop notification, without blocking and without complaining if it is missing.
pub fn notifica(titolo: &str, testo: &str) { std::process::Command::new("notify-send").args(["-a", "Tizzone", titolo, testo]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().map(|mut k| { std::thread::spawn(move || k.wait().ok()); }).ok(); }

#[cfg(test)]
mod t {
    use super::*;
    use std::io::{Read, Write};
    #[test] fn sezioni() { assert_eq!(sezione("### PLAN\na\n### NEXT\nfai b\nin c\n", "NEXT"), "fai b\nin c"); assert_eq!(sezione("**NEXT**\nx", "NEXT"), "x"); assert_eq!(sezione("niente", "NEXT"), ""); }

    /// A fake server that answers in order: ("run", command) calls a tool, ("", text) answers.
    fn finto(r: Vec<(&'static str, &'static str)>) -> (Server, std::sync::Arc<std::sync::Mutex<Vec<Value>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let addr = l.local_addr().unwrap().to_string();
        let visti = std::sync::Arc::new(std::sync::Mutex::new(vec![])); let v = visti.clone();
        std::thread::spawn(move || for (n, t) in r {
            let (mut s, _) = l.accept().unwrap(); let mut b = vec![]; let mut x = [0u8; 65536];
            let corpo = loop { let k = s.read(&mut x).unwrap(); b.extend_from_slice(&x[..k]); let q = String::from_utf8_lossy(&b).into_owned(); if let Some(h) = q.find("\r\n\r\n") { let len: usize = q[..h].lines().find_map(|l| l.strip_prefix("Content-Length: ")).unwrap().parse().unwrap(); if b.len() >= h + 4 + len { break serde_json::from_slice::<Value>(&b[h + 4..h + 4 + len]).unwrap(); } } };
            v.lock().unwrap().push(corpo);
            let d = if n.is_empty() { json!({"content": t}) } else { json!({"tool_calls": [{"index": 0, "id": "c", "function": {"name": n, "arguments": json!({"cmd": t}).to_string()}}]}) };
            let o = format!("data: {}\n\ndata: [DONE]\n\n", json!({"choices": [{"delta": d, "finish_reason": "stop"}]}));
            write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{o}", o.len()).unwrap();
        });
        (Server { addr, model: "x".into(), extra: json!({}), timeout: 20, ferma: Default::default() }, visti)
    }
    fn corri(nome: &str, g: Gradini, r: Vec<(&'static str, &'static str)>) -> (Fine, Vec<String>, Vec<Value>) {
        let d = std::env::temp_dir().join(format!("tizzone-sc-{nome}-{}", std::process::id())); std::fs::remove_dir_all(&d).ok(); std::fs::create_dir_all(&d).unwrap();
        let (sv, visti) = finto(r); let bx = Box_ { root: d.clone(), net: false, timeout: 20, max_out: 4000, ferma: sv.ferma.clone(), sola_lettura: false, tmp: None };
        let l = Lavoro { sv: &sv, bx: &bx, lim: Limits { steps: 10, ctx: 60000, secs: 60.0, ..Default::default() }, gradini: g, richiesta: "scrivi a.py".into(), cambiati: &|| if d.join("a.py").is_file() { vec!["a.py".into()] } else { vec![] } };
        let mut m = vec![json!({"role": "system", "content": "s"}), json!({"role": "user", "content": "scrivi a.py"})]; let mut note = vec![];
        let f = l.vai(&mut m, &mut |t| if let Tappa::Avviso { testo, .. } = t { note.push(testo) }).unwrap(); std::fs::remove_dir_all(&d).ok();
        let v = visti.lock().unwrap().clone(); (f, note, v)
    }
    const MALE: (&str, &str) = ("run", "echo 'def f(:' > a.py"); const BENE: (&str, &str) = ("run", "echo 'x = 1' > a.py"); const OK: (&str, &str) = ("", "fatto");
    #[test] fn diretto() { let (f, _, _) = corri("1", Gradini { revisore: false, ..Gradini::tutti() }, vec![BENE, OK]); assert_eq!((f.stop.as_str(), f.gradino), ("finito", 1)); }
    #[test] fn solo_parole() { let (f, _, v) = corri("0", Gradini::tutti(), vec![OK]); assert_eq!((f.stop.as_str(), f.gradino, v.len()), ("finito", 1, 1)); }
    #[test] fn corretto() {
        let (f, _, v) = corri("2", Gradini { revisore: false, ..Gradini::tutti() }, vec![MALE, OK, BENE, OK]); assert_eq!((f.stop.as_str(), f.gradino), ("finito", 2));
        assert!(v[2]["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().contains("a.py does not parse"));
    }
    #[test] fn ricominciato() {
        let (f, n, v) = corri("3", Gradini { revisore: false, ..Gradini::tutti() }, vec![MALE, OK, OK, OK, ("", "appunti: provato x"), BENE, OK]);
        assert_eq!((f.stop.as_str(), f.gradino, n.len()), ("finito", 3, 2)); let u = v[5]["messages"].as_array().unwrap(); assert_eq!(u.len(), 2); assert!(u[1]["content"].as_str().unwrap().contains("appunti: provato x"));
    }
    #[test] fn rivisto() {
        let (f, _, v) = corri("4", Gradini::tutti(), vec![BENE, OK, ("run", "echo y > a.py"), ("", "VERDICT: PROBLEMS\n- manca f, provato con python"), BENE, OK]);
        assert_eq!((f.stop.as_str(), f.gradino), ("finito", 4)); assert!(v[3]["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().contains("Read-only")); assert!(v[4]["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().contains("manca f"));
    }
    #[test] fn obiettivo() {
        let d = std::env::temp_dir().join(format!("tizzone-ob-{}", std::process::id())); std::fs::remove_dir_all(&d).ok(); std::fs::create_dir_all(&d).unwrap();
        let (sv, visti) = finto(vec![("", "- esiste a.py\n- vale 2"), BENE, OK, ("", "- YES: esiste\n- NO: vale 2, vale 1\nVERDICT: NOT REACHED"), ("run", "echo 'x = 2' > a.py"), OK, ("", "- YES: tutto\nVERDICT: REACHED")]);
        let bx = Box_ { root: d.clone(), net: false, timeout: 20, max_out: 4000, ferma: sv.ferma.clone(), sola_lettura: false, tmp: None };
        let l = Lavoro { sv: &sv, bx: &bx, lim: Limits { steps: 10, ctx: 60000, secs: 60.0, ..Default::default() }, gradini: Gradini { revisore: false, ..Gradini::tutti() }, richiesta: "g".into(), cambiati: &|| if d.join("a.py").is_file() { vec!["a.py".into()] } else { vec![] } };
        let mut m = vec![json!({"role": "user", "content": "g"})]; let f = l.obiettivo(&mut m, "g", &mut |_| {}).unwrap(); std::fs::remove_dir_all(&d).ok();
        assert_eq!(f.stop, "finito"); let v = visti.lock().unwrap(); assert_eq!(v.len(), 7); assert!(v[1]["messages"][0]["content"].as_str().unwrap().contains("- vale 2")); assert!(v[4]["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().contains("- NO: vale 2, vale 1"));
    }
    #[test] fn squadra_e_resa() {
        let capo = ("", "### PLAN\npiano\n### NEXT\nrifai il file"); let g = Gradini { correzioni: 0, ripartenza: false, revisore: false, ..Gradini::tutti() };
        let (f, _, v) = corri("5", g, vec![MALE, OK, capo, BENE, ("", "ok\n### NOTES\nfunziona")]); assert_eq!((f.stop.as_str(), f.gradino), ("finito", 5)); assert!(v[3]["messages"][1]["content"].as_str().unwrap().contains("YOUR TASK: rifai il file"));
        let (f, _, _) = corri("6", g, vec![MALE, OK, capo, OK, capo]); assert_eq!(f.stop, "non riuscito"); // same task twice: it gives up
    }
}
