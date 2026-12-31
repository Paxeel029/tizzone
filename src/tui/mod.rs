//! The interface: a full-screen conversation, the fuse that burns with the context, the flame of the running model.
//! It does nothing the engine did not already do: it shows chat and agent, and starts or stops the model.
mod copia;
mod disegno; mod fuoco; mod testo;
use copia::{Clic, Sel, Vista};
use crate::agent::{self, Ev, Permesso};
use crate::api::{self, Call, Ferma, Pezzo, Reply, Server};
use crate::mcp::Parco;
use crate::modelli::{self, MODELLI};
use crate::skill;
use crate::scala::{self, Gradini, Tappa};
use crate::verifica::Esito;
use crate::sessioni::{self, Copie, Turno, Voce};
use crate::tools::Box_;
use ratatui::crossterm::{event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers as Mod, MouseButton, MouseEvent, MouseEventKind}, execute, terminal};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{mpsc::{channel, Receiver, Sender}, Arc, Mutex, Weak};
use std::time::{Duration, Instant};

pub enum Msg {
    Testo(String), Pensiero(String), Argomenti(String, String), Chiama(Call), Esito(String), Passo(Box<Reply>),
    Nota(String), Controllo(Esito), Avviso(String, bool), Guida(String), Chiedi(Call, Sender<Permesso>), Turno(Turno),
    Fine(Vec<Value>, Result<String, String>),
    Acceso(usize, u64, Result<String, String>), Conta(Weak<()>, Instant, u64), Spento(Result<(), String>), Trovato(Option<usize>),
}

pub enum Tipo {
    Utente(String), Testo(String), Nota(String), Errore(String), Stat(String), Controllo { male: bool, testo: String },
    Pensiero { testo: String, da: Instant, secs: Option<f64> },
    Strumento { nome: String, args: Value, esito: Option<String> },
}
pub struct Blocco { pub tipo: Tipo, pub cache: Option<(usize, bool, modelli::Rgb, Vec<ratatui::text::Line<'static>>)> }

pub struct Lavoro { ferma: Ferma, pub da: Instant, pub stato: String, righe: usize, vivo: Arc<()>, conti: VecDeque<(Instant, u64)>, pensati: (u64, f64), detti: (u64, f64), passi: usize, scritti: u64, sec_scritti: f64, conto: String, guida: agent::Guida }
pub struct Carico { pub i: usize, pub da: Instant, gruppo: u32, giro: u64 }
pub struct Scelta { pub riga: usize, pub pensa: usize }
pub struct Domanda { pub call: Call, tx: Sender<Permesso>, pub perche: bool }
pub struct Elenco { pub riga: usize, pub voci: Vec<Voce> }
#[derive(Clone, Copy, PartialEq)]
pub enum Modo { Chat, Conferma, Libero }
impl Modo {
    pub fn nome(self) -> &'static str { match self { Modo::Chat => "chat", Modo::Conferma => tr!("agente, chiede", "agent, asks"), Modo::Libero => tr!("agente libero", "free agent") } }
    pub fn spiega(self) -> &'static str { match self { Modo::Chat => tr!("chat: non tocca i file", "chat: does not touch files"), Modo::Conferma => tr!("agente: ti chiede prima di scrivere o eseguire", "agent: asks before writing or running"), Modo::Libero => tr!("agente libero: scrive ed esegue qui senza chiedere", "free agent: writes and runs here without asking") } }
    fn chiave(self) -> &'static str { match self { Modo::Chat => "chat", Modo::Conferma => "conferma", Modo::Libero => "libero" } }
}

/// (italiano, english, cosa fa, what it does). The Italian name is also the internal key; both always work.
pub const COMANDI: &[(&str, &str, &str, &str)] = &[
    ("goal", "goal", "un obiettivo: lavora finché non è raggiunto davvero", "a goal: works until it is really reached"),
    ("modello", "model", "modello e ragionamento", "model and reasoning"),
    ("conferma", "ask", "agente che chiede prima di scrivere o eseguire", "agent that asks before writing or running"),
    ("libero", "free", "agente che lavora senza chiedere", "agent that works without asking"),
    ("chat", "chat", "solo conversazione, non tocca i file", "conversation only, does not touch files"),
    ("annulla", "undo", "rimette i file com'erano prima dell'ultimo turno", "puts the files back as they were before the last turn"),
    ("riprendi", "resume", "riapre una conversazione di questa cartella", "reopens a conversation of this folder"),
    ("istruzioni", "rules", "le tue regole per il modello", "your own rules for the model"),
    ("skill", "skills", "le note di mestiere che sa usare", "the craft notes it can use"),
    ("mcp", "mcp", "collega un browser, shadcn, Sculta", "connects a browser, shadcn, Sculta"),
    ("rete", "net", "permette ai comandi di usare internet", "lets the commands use the internet"),
    ("copia", "copy", "copia l'ultima risposta negli appunti", "copies the last answer to the clipboard"),
    ("nuova", "new", "ricomincia da capo", "starts over"),
    ("spegni", "stop", "spegne il modello e libera la scheda video", "stops the model and frees the graphics card"),
    ("aiuto", "help", "tasti e comandi", "keys and commands"),
    ("esci", "quit", "chiude; il modello resta acceso", "closes; the model stays on"),
];
pub fn comandi() -> impl Iterator<Item = (&'static str, &'static str)> { COMANDI.iter().map(|c| if crate::lingua::italiano() { (c.0, c.2) } else { (c.1, c.3) }) }

/// Reasoning and answer have different speeds: if both are there, and long enough to measure, they are told apart.
fn velocita_finale(p: (u64, f64), d: (u64, f64), media: f64) -> String {
    if p.0 >= 40 && d.0 >= 40 && p.1 > 0.2 && d.1 > 0.2 { tr!("pensa {:.0} · scrive {:.0} tok/s", "thinks {:.0} · writes {:.0} tok/s", p.0 as f64 / p.1, d.0 as f64 / d.1) } else { format!("{media:.0} tok/s") }
}

pub struct App {
    pub dir: PathBuf, pub modo: Modo, sempre: bool, pub chiede: Option<Domanda>, pub elenco: Option<Elenco>, pub istruisce: Option<usize>, sess: PathBuf, turni: Vec<Turno>, pub obiettivo: Option<String>, pub rete: bool, date: Vec<String>, parco: Arc<Mutex<Parco>>, pub mcp: Option<(usize, Vec<crate::mcp::Voce>)>, pub accesi: Vec<String>, pub acceso: Option<usize>, pub cerco: bool, pub carico: Option<Carico>, pub spengo: bool, giro: u64,
    pub pensa: String, pub msgs: Vec<Value>, pub blocchi: Vec<Blocco>, pub lavoro: Option<Lavoro>, pub scelta: Option<Scelta>,
    pub scritto: Vec<char>, pub cur: usize, storia: Vec<String>, sfoglia: Option<usize>, pub menu: usize,
    pub scorri: usize, pub aperto: bool, pub usati: u64, pub avviso: Option<(String, Instant)>, uscita: Option<Instant>, fine: bool,
    pub vista: Option<Vista>, pub sel: Option<Sel>, clic: Option<Clic>,
    pub fuoco: fuoco::Fuoco, pub dado: fuoco::Dado, ultimo_tasto: Instant, tx: Sender<Msg>, rx: Receiver<Msg>,
}

impl App {
    fn new(dir: PathBuf) -> App {
        let (tx, rx) = channel();
        let casa = std::env::var_os("HOME").map(PathBuf::from).and_then(|h| h.canonicalize().ok());
        // in the home folder it starts in chat: the agent could touch any file
        let progetto = Some(&dir) != casa.as_ref() && dir.parent().is_some();
        let modo = if !progetto { Modo::Chat } else { match sessioni::pref("modo").as_str() { Some("libero") => Modo::Libero, Some("chat") => Modo::Chat, _ => Modo::Conferma } };
        App { modo, sempre: false, chiede: None, elenco: None, istruisce: None, sess: sessioni::nuova(), turni: vec![], obiettivo: None, rete: false, date: vec![], parco: Arc::new(Mutex::new(Parco::leggi())), mcp: None, accesi: vec![], dir, acceso: None, cerco: true, carico: None, spengo: false, giro: 0, pensa: "high".into(), msgs: vec![], blocchi: vec![], lavoro: None, scelta: None,
            scritto: vec![], cur: 0, storia: vec![], sfoglia: None, menu: 0, scorri: 0, aperto: false, usati: 0, avviso: None, uscita: None, fine: false,
            vista: None, sel: None, clic: None, fuoco: fuoco::Fuoco::new(19, 8), dado: fuoco::Dado::new(), ultimo_tasto: Instant::now(), tx, rx }
    }

    pub fn attivo(&self) -> Option<usize> { self.carico.as_ref().map(|c| c.i).or(self.acceso) }
    pub fn tinta(&self) -> modelli::Rgb { self.scelta.as_ref().and_then(|s| MODELLI.get(s.riga)).or(self.attivo().map(|i| &MODELLI[i])).map(|m| m.colore).unwrap_or(fuoco::CENERE) }
    pub fn ctx(&self) -> u64 { self.attivo().map(|i| MODELLI[i].ctx).unwrap_or(65536) }
    /// tok/s while writing: the tokens counted by the engine in the last two seconds of this phase (thinks, writes...).
    pub fn velocita(&self) -> Option<f64> {
        let c = &self.lavoro.as_ref()?.conti; let (a, b) = (c.front()?, c.back()?); let s = (b.0 - a.0).as_secs_f64();
        (s > 0.5 && b.1 > a.1 && b.0.elapsed() < Duration::from_secs(2)).then(|| (b.1 - a.1) as f64 / s)
    }
    /// Asks the engine, three times a second, how many tokens it wrote. Stops by itself when the work ends.
    fn conta(&self) {
        let Some(l) = &self.lavoro else { return };
        let (tx, vivo) = (self.tx.clone(), Arc::downgrade(&l.vivo));
        std::thread::spawn(move || { let addr = modelli::indirizzo(); while vivo.strong_count() > 0 {
            if let Some(n) = api::get(&addr, "/slots").ok().and_then(|v| v.as_array()?.iter().find(|s| s["is_processing"] == true)?["generated"].as_u64()).filter(|n| *n > 0) { if tx.send(Msg::Conta(vivo.clone(), Instant::now(), n)).is_err() { return; } }
            std::thread::sleep(Duration::from_millis(330));
        } });
    }
        fn occupato(&mut self) -> bool { if self.lavoro.is_some() { self.avvisa(tr!("prima ferma la risposta con Esc", "stop the answer first, with Esc")); true } else { false } }
    pub fn avvisa(&mut self, s: &str) { self.avviso = Some((s.into(), Instant::now())); }
    fn metti(&mut self, tipo: Tipo) { self.blocchi.push(Blocco { tipo, cache: None }); }

    /// The commands matching what is being typed after "/".
    pub fn proposte(&self) -> Vec<(&'static str, &'static str)> {
        if self.scritto.first() != Some(&'/') || self.scritto.iter().any(|c| c.is_whitespace()) || self.scelta.is_some() || self.istruisce.is_some() || self.chiede.is_some() { return vec![]; }
        let s: String = self.scritto[1..].iter().collect::<String>().to_lowercase();
        let (it, mut v) = (crate::lingua::italiano(), vec![]);
        for c in COMANDI { let (mio, altro) = if it { (c.0, c.1) } else { (c.1, c.0) }; if mio.starts_with(&s) || (!s.is_empty() && altro == s) { v.push((mio, if it { c.2 } else { c.3 })); } }
        v
    }

    fn scegli(&mut self) {
        let u = sessioni::pref("modello");
        let riga = self.attivo().or_else(|| MODELLI.iter().position(|m| u == m.nome)).unwrap_or(0);
        self.scelta = Some(Scelta { riga, pensa: 0 }); self.sistema_pensa();
    }
    fn sistema_pensa(&mut self) {
        let Some(s) = &mut self.scelta else { return }; let Some(m) = MODELLI.get(s.riga) else { return };
        let l = sessioni::pref("ragiona")[m.nome].as_str().map(String::from).unwrap_or("high".into());
        s.pensa = m.livelli.iter().position(|x| *x == l).unwrap_or(0);
    }

    fn accendi(&mut self, i: usize) {
        let m = &MODELLI[i];
        sessioni::salva_pref("modello", json!(m.nome));
        let mut r = Some(sessioni::pref("ragiona")).filter(Value::is_object).unwrap_or(json!({})); r[m.nome] = json!(self.pensa); sessioni::salva_pref("ragiona", r);
        if self.acceso == Some(i) { self.avvisa(&tr!("ragionamento {}", "reasoning {}", modelli::livello(&self.pensa))); return; }
        self.acceso = None; self.giro += 1;
        match modelli::accendi(m) {
            Err(e) => self.metti(Tipo::Errore(tr!("non riesco ad accendere {}: {e}", "cannot start {}: {e}", m.nome))),
            Ok(mut k) => {
                self.carico = Some(Carico { i, da: Instant::now(), gruppo: k.id(), giro: self.giro });
                let (tx, giro) = (self.tx.clone(), self.giro);
                std::thread::spawn(move || {
                    let mut b = vec![]; k.stdout.take().unwrap().read_to_end(&mut b).ok();
                    let (s, st) = (String::from_utf8_lossy(&b).into_owned(), k.wait());
                    let r = if st.is_ok_and(|x| x.success()) { Ok(s) } else { Err(s.trim().chars().rev().take(700).collect::<Vec<_>>().into_iter().rev().collect()) };
                    tx.send(Msg::Acceso(i, giro, r)).ok();
                });
            }
        }
    }

    fn spegni(&mut self) {
        if self.lavoro.is_some() { self.avvisa(tr!("prima ferma la risposta con Esc", "stop the answer first, with Esc")); return; }
        if self.acceso.is_none() && self.carico.is_none() { self.avvisa(tr!("è già spento", "it is already off")); return; }
        self.abbandona_carico(); self.acceso = None; self.spengo = true;
        let tx = self.tx.clone(); std::thread::spawn(move || { tx.send(Msg::Spento(modelli::spegni())).ok(); });
    }
    fn abbandona_carico(&mut self) {
        if let Some(c) = self.carico.take() { self.giro += 1; std::process::Command::new("kill").args(["-TERM", "--", &format!("-{}", c.gruppo)]).stderr(std::process::Stdio::null()).status().ok(); }
    }

    fn cambia_modo(&mut self, m: Modo) {
        if self.occupato() { return; }
        self.modo = m; self.sempre = false; sessioni::salva_pref("modo", json!(m.chiave())); self.avvisa(m.spiega());
    }

    fn comando(&mut self, c: &str) {
        let c = COMANDI.iter().find(|x| x.0 == c || x.1 == c).map(|x| x.0).unwrap_or(c);
        match c {
            "modello" => if !self.occupato() { self.scegli() },
            "chat" => self.cambia_modo(Modo::Chat), "conferma" => self.cambia_modo(Modo::Conferma), "libero" => self.cambia_modo(Modo::Libero),
            "nuova" => if !self.occupato() { self.msgs.clear(); self.blocchi.clear(); self.usati = 0; self.scorri = 0; self.sess = sessioni::nuova(); self.sempre = false; self.date.clear(); },
            "goal" => { self.scritto = "/goal ".chars().collect(); self.cur = self.scritto.len(); self.avvisa(tr!("scrivi l'obiettivo dopo /goal", "write the goal after /goal")); }
            "rete" => if !self.occupato() { self.rete = !self.rete; self.avvisa(if self.rete { tr!("rete accesa: i comandi dell'agente possono usare internet", "network on: the agent's commands can use the internet") } else { tr!("rete spenta", "network off") }); },
            "mcp" => if !self.occupato() { let v = self.parco.lock().unwrap().elenco(); self.mcp = Some((0, v)); },
            "skill" => {
                let mut s = String::from(tr!("Le sceglie il programma in base alla richiesta, al massimo due per volta.\n\n", "Tizzone picks them from your request, two at most.\n\n"));
                for k in skill::tutte() { s.push_str(&format!("- **{}**{} {}\n", k.nome, if k.tua { tr!(" (tua)", " (yours)") } else { "" }, k.quando.iter().take(6).cloned().collect::<Vec<_>>().join(", "))); }
                s.push_str(&tr!("\nPer aggiungerne una crea un file `.md` in `{}`: prima riga `# nome`, seconda `when: parole, chiave`, poi il testo.", "\nTo add one create an `.md` file in `{}`: first line `# name`, second `when: key, words`, then the text.", skill::cartella().display()));
                self.metti(Tipo::Nota(s)); self.scorri = 0;
            }
            "copia" => match self.blocchi.iter().rev().find_map(|b| if let Tipo::Testo(s) = &b.tipo { Some(s.trim().to_string()) } else { None }) { Some(t) if !t.is_empty() => self.copia(&t), _ => self.avvisa(tr!("non c'è ancora una risposta da copiare", "there is no answer to copy yet")) },
            "spegni" => self.spegni(),
            "esci" => self.fine = true,
            "annulla" => if !self.occupato() { self.annulla() },
            "riprendi" => if !self.occupato() {
                let voci = sessioni::elenco(&self.dir);
                if voci.is_empty() { self.avvisa(tr!("nessuna conversazione salvata in questa cartella", "no saved conversation in this folder")) } else { self.elenco = Some(Elenco { riga: 0, voci }) }
            },
            "istruzioni" => if !self.occupato() {
                let i = self.attivo().or_else(|| MODELLI.iter().position(|m| sessioni::pref("modello") == m.nome)).unwrap_or(0);
                self.scritto = sessioni::istruzioni(MODELLI[i].nome).chars().collect(); self.cur = self.scritto.len(); self.istruisce = Some(i);
            },
            _ => {
                let mut s = String::from(tr!("**Tasti**\n- `Invio` manda, `Alt+Invio` va a capo\n- Scrivi mentre lavora: lo legge al passo successivo\n- `Esc` ferma\n- `Maiusc+Tab` cambia modo: chat, agente che chiede, agente libero\n- `Ctrl+O` apre e chiude ragionamenti e risultati\n- `Pag↑` `Pag↓` o la rotella per scorrere, trascina con il mouse per copiare\n- Doppio clic copia una parola, triplo clic la riga intera, `/copia` l'ultima risposta\n- `Ctrl+C` due volte per uscire\n\n**Comandi**\n", "**Keys**\n- `Enter` sends, `Alt+Enter` starts a new line\n- Type while it works: it reads you at the next step\n- `Esc` stops\n- `Shift+Tab` changes mode: chat, agent that asks, free agent\n- `Ctrl+O` opens and closes reasoning and results\n- `PgUp` `PgDn` or the wheel to scroll, drag with the mouse to copy\n- Double click copies a word, triple click the whole line, `/copy` the last answer\n- `Ctrl+C` twice to quit\n\n**Commands**\n"));
                for (a, b) in comandi() { s.push_str(&format!("- `/{a}` {b}\n")); }
                self.metti(Tipo::Nota(s)); self.scorri = 0;
            }
        }
    }

    fn annulla(&mut self) {
        let Some(t) = self.turni.pop() else { self.avvisa(tr!("niente da annullare in questa conversazione", "nothing to undo in this conversation")); return };
        match Copie::apri(&self.dir).and_then(|c| c.annulla(&t)) {
            None => self.metti(Tipo::Errore(tr!("non riesco a leggere la copia dei file: non ho cambiato niente", "cannot read the copy of the files: nothing was changed").into())),
            Some((si, no)) => {
                let l = |v: &[String]| v.iter().take(12).map(|f| format!("`{f}`")).collect::<Vec<_>>().join(", ") + if v.len() > 12 { tr!(" e altri", " and more") } else { "" };
                let mut s = if si.is_empty() { tr!("Nessun file da rimettere a posto.", "No file to put back.").to_string() } else { tr!("Riportati a prima: {}.", "Put back: {}.", l(&si)) };
                if !no.is_empty() { s.push_str(&tr!("\nLasciati come sono, perché sono cambiati dopo: {}.", "\nLeft alone because they changed later: {}.", l(&no))); }
                // the model must know, otherwise it believes its changes are still there
                if !si.is_empty() { { let (c, v): (Vec<&String>, Vec<&String>) = si.iter().partition(|f| self.dir.join(f).exists()); let j = |v: &[&String]| if v.is_empty() { "none".to_string() } else { v.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ") }; let nota = format!("[I undid your last changes. Files that no longer exist: {}. Files back to their previous content: {}]", j(&v), j(&c)); self.msgs.push(json!({"role": "user", "content": nota})); } self.msgs.push(json!({"role": "assistant", "content": "Ok."})); sessioni::salva(&self.sess, &self.dir, &self.msgs); }
                self.metti(Tipo::Nota(s));
            }
        }
        self.scorri = 0;
    }

    fn riprendi(&mut self, v: Voce) {
        let Some(m) = sessioni::carica(&v.file) else { self.avvisa(tr!("non riesco a leggere quella conversazione", "cannot read that conversation")); return };
        self.date.clear(); self.blocchi.clear(); self.turni.clear(); self.usati = 0; self.scorri = 0; self.sess = v.file;
        for (n, x) in m.iter().enumerate() {
            // the program's messages are not the user's words
            if x["role"] == "assistant" && n > 0 && m[n - 1]["content"].as_str().is_some_and(|t| t.starts_with("[I undid")) { continue; }
            if let Some(q) = x["content"].as_str().filter(|_| x["role"] == "user").and_then(|t| t.strip_prefix("[I undid")) { self.metti(Tipo::Nota(tr!("qui hai annullato le modifiche ({})", "here you undid the changes ({})", q.split_once("exist: ").map(|x| x.1).unwrap_or("").trim_end_matches(']').replace(". Files back to their previous content: ", ", ").split(", ").filter(|s| *s != "none").collect::<Vec<_>>().join(", ")))); continue; }
            let t = x["content"].as_str().unwrap_or("").to_string();
            match x["role"].as_str().unwrap_or("") {
                "user" => { for k in skill::tutte() { if t.contains(&format!("\n## {}\n", k.nome)) && !self.date.contains(&k.nome) { self.date.push(k.nome); } } self.metti(Tipo::Utente(skill::stacca(&t).into())) }
                "assistant" => {
                    if !t.trim().is_empty() { self.metti(Tipo::Testo(t)); }
                    for c in x["tool_calls"].as_array().into_iter().flatten() { self.metti(Tipo::Strumento { nome: c["function"]["name"].as_str().unwrap_or("").into(), args: serde_json::from_str(c["function"]["arguments"].as_str().unwrap_or("")).unwrap_or(json!({})), esito: None }); }
                }
                "tool" => if let Some(Blocco { tipo: Tipo::Strumento { esito, .. }, .. }) = self.blocchi.iter_mut().find(|b| matches!(b.tipo, Tipo::Strumento { esito: None, .. })) { *esito = Some(t); },
                _ => {}
            }
        }
        self.msgs = m; self.avvisa(tr!("conversazione riaperta", "conversation reopened"));
    }

    fn rispondi(&mut self, p: Permesso) { if let Some(d) = self.chiede.take() { d.tx.send(p).ok(); self.scritto.clear(); self.cur = 0; } }

    fn manda(&mut self) {
        let mut t: String = self.scritto.iter().collect::<String>().trim().to_string();
        if let Some(i) = self.istruisce.take() {
            let r = sessioni::salva_istruzioni(MODELLI[i].nome, &t); self.scritto.clear(); self.cur = 0;
            self.avvisa(&match r { Err(e) => tr!("non salvate: {e}", "not saved: {e}",), _ if t.is_empty() => tr!("nessuna istruzione", "no instructions").into(), _ if t.chars().count() > 1500 => tr!("salvate, ma sono lunghe: lo rallentano e le segue peggio", "saved, but they are long: slower, and followed less well").into(), _ => tr!("salvate per {}", "saved for {}", MODELLI[i].nome) }); return;
        }
        if t.is_empty() { return; }
        let goal = t.strip_prefix("/goal ").map(|g| g.trim().to_string()).filter(|g| !g.is_empty());
        if let Some(c) = t.strip_prefix('/').filter(|c| !c.contains(char::is_whitespace)) {
            let p = self.proposte();
            if let Some(x) = p.get(self.menu.min(p.len().saturating_sub(1))) { self.scritto.clear(); self.cur = 0; self.menu = 0; self.comando(x.0); return; }
            if !c.contains('/') { self.avvisa(&tr!("/{c} non esiste: scrivi / per vedere i comandi", "/{c} does not exist: type / to see the commands",)); return; }
        }
        if let Some(l) = &self.lavoro {
            if self.modo == Modo::Chat { self.avvisa(tr!("sta ancora rispondendo: Esc per fermarlo", "still answering: Esc stops it")); return; }
            l.guida.lock().unwrap().push(t); self.scritto.clear(); self.cur = 0; self.avvisa(tr!("lo legge al prossimo passo", "it reads this at the next step")); return;
        }
        if self.carico.is_some() { self.avvisa(tr!("il modello si sta accendendo, un attimo", "the model is starting, one moment")); return; }
        if goal.is_some() && self.modo == Modo::Chat { self.modo = Modo::Conferma; self.avvisa(tr!("per un obiettivo serve l'agente: ti chiede prima di scrivere", "a goal needs the agent: it asks before writing")); }
        let Some(i) = self.acceso else { self.scegli(); self.avvisa(tr!("prima accendi un modello: il testo resta qui", "start the model first: your text stays here")); return };
        self.scritto.clear(); self.cur = 0; self.sfoglia = None; self.scorri = 0;
        if self.storia.last() != Some(&t) { self.storia.push(t.clone()); }
        self.metti(Tipo::Utente(t.clone()));
        if let Some(g) = &goal { t = g.clone(); }
        // craft notes are attached to the message: the start of the conversation stays the same
        let scelte = skill::scegli(&skill::tutte(), &t, (self.modo != Modo::Chat).then_some(self.dir.as_path()), &self.date);
        if !scelte.is_empty() { self.date.extend(scelte.iter().map(|s| s.nome.clone())); self.metti(Tipo::Nota(tr!("usa le note: {}", "uses notes: {}", scelte.iter().map(|s| s.nome.as_str()).collect::<Vec<_>>().join(", ")))); }
        if self.modo != Modo::Chat { let mut p = self.parco.lock().unwrap(); for m in scelte.iter().filter_map(|s| s.mcp.as_deref()) { p.suggerito(m, &self.dir); } self.accesi = p.elenco().into_iter().filter(|v| v.acceso).map(|v| v.nome).collect(); }
        self.msgs.push(json!({"role": "user", "content": skill::attacca(&t, &scelte)}));
        self.obiettivo = goal.clone();
        let (ferma, guida) = (Ferma::default(), agent::Guida::default());
        self.lavoro = Some(Lavoro { ferma: ferma.clone(), da: Instant::now(), stato: tr!("aspetta il modello", "waiting for the model").into(), righe: 0, vivo: Arc::new(()), conti: VecDeque::new(), pensati: (0, 0.0), detti: (0, 0.0), passi: 0, scritti: 0, sec_scritti: 0.0, conto: String::new(), guida: guida.clone() });
        let (tx, m, modo, dir, pensa, mut msgs) = (self.tx.clone(), &MODELLI[i], self.modo, self.dir.clone(), self.pensa.clone(), self.msgs.clone());
        let (sempre, rete, parco) = (self.sempre, self.rete, self.parco.clone());
        let usati = self.usati;
        self.conta();
        std::thread::spawn(move || {
            let addr = modelli::indirizzo();
            let mut extra: Value = serde_json::from_str(m.opts).unwrap();
            let livello = if m.livelli.contains(&pensa.as_str()) { pensa.as_str() } else { m.livelli[0] };
            extra["reasoning_effort"] = json!(livello); extra["max_tokens"] = json!(32768);
            let model = modelli::nome_sul_server();
            let mie = sessioni::istruzioni(m.nome);
            let sv = Server { addr, model, extra, timeout: 900, ferma };
            let pezzo = |p: Pezzo| { tx.send(match p { Pezzo::Testo(s) => Msg::Testo(s.into()), Pezzo::Pensiero(s) => Msg::Pensiero(s.into()), Pezzo::Argomenti(n, s) => Msg::Argomenti(n.into(), s.into()) }).ok(); };
            let sistema = |testo: String, msgs: &mut Vec<Value>| {
                if msgs.first().is_some_and(|x| x["role"] == "system") { msgs.remove(0); }
                if !testo.is_empty() { msgs.insert(0, json!({"role": "system", "content": testo})); }
            };
            let r = if modo != Modo::Chat {
                sistema(if mie.is_empty() { agent::system().into() } else { format!("{}\n\nThe user's own instructions:\n{mie}", agent::system()) }, &mut msgs);
                let copie = Copie::apri(&dir); let prima = copie.as_ref().and_then(Copie::foto);
                if prima.is_none() { tx.send(Msg::Nota(tr!("cartella troppo grande per la copia automatica: /annulla qui non funziona", "folder too big for the automatic copy: /undo does not work here").into())).ok(); }
                for a in parco.lock().unwrap().prepara(&sv.ferma, &dir) { tx.send(Msg::Nota(a)).ok(); }
                let tmp = crate::tools::Provvisoria::nuova();
                let bx = Box_ { root: dir, net: rete, timeout: 120, max_out: 8000, ferma: sv.ferma.clone(), sola_lettura: false, tmp: tmp.as_ref().map(|t| t.0.clone()) };
                let sempre = std::cell::Cell::new(sempre);
                let permesso = |c: &Call| -> Permesso {
                    // "free" is about the folder: a connected program can touch the rest of the computer, so it asks at least once
                    if sempre.get() || (modo == Modo::Libero && matches!(c.name.as_str(), "write" | "edit" | "run")) { return Permesso::Si; }
                    let (a, b) = channel(); tx.send(Msg::Chiedi(c.clone(), a)).ok();
                    match b.recv() { Ok(Permesso::No(s)) if s == SEMPRE => { sempre.set(true); Permesso::Si } Ok(p) => p, Err(_) => Permesso::No(String::new()) }
                };
                let lim = agent::Limits { steps: 40, ctx: m.ctx, secs: 3600.0, pensa: modelli::tetto(livello), guida: Some(guida), permesso: Some(&permesso as &dyn Fn(&Call) -> Permesso), mcp: Some(&*parco) };
                // the request as the checker sees it: the user's last messages, the newest at the bottom
                let mut q: Vec<&str> = msgs.iter().filter(|x| x["role"] == "user").filter_map(|x| x["content"].as_str()).filter(|t| !t.starts_with('[')).map(skill::stacca).collect(); let q = q.split_off(q.len().saturating_sub(4)).join("\n\nThen the user asked:\n");
                let toccati = std::cell::RefCell::new(std::collections::BTreeSet::<String>::new()); // if the folder is too big for the copy
                let l = scala::Lavoro { sv: &sv, bx: &bx, lim, gradini: Gradini { revisore: goal.is_none() && sessioni::pref("revisore").as_bool().unwrap_or(true), ..Gradini::tutti() }, richiesta: q,
                    cambiati: &|| match (&copie, &prima) { (Some(c), Some(p)) => c.cambiati(p), _ => toccati.borrow().iter().cloned().collect() } };
                let mut dire = |t: Tappa| { tx.send(match t {
                    Tappa::Agente(Ev::Pezzo(p)) => { pezzo(p); return }
                    Tappa::Agente(Ev::Chiama(c)) => { if c.name == "write" || c.name == "edit" { if let Some(p) = serde_json::from_str::<Value>(&c.args).ok().and_then(|a| a["path"].as_str().map(|p| p.trim_start_matches("/w/").trim_start_matches("./").to_string())) { toccati.borrow_mut().insert(p); } } Msg::Chiama(c.clone()) }
                    Tappa::Agente(Ev::Esito(_, o)) => Msg::Esito(o.into()),
                    Tappa::Agente(Ev::Passo(r)) => Msg::Passo(Box::new(r.clone())),
                    Tappa::Agente(Ev::Nota(n)) => Msg::Nota(n.into()),
                    Tappa::Agente(Ev::Guida(g)) => Msg::Guida(g.into()),
                    Tappa::Controllo(e) => Msg::Controllo(e.clone()),
                    Tappa::Avviso { testo, forte } => Msg::Avviso(testo, forte),
                }).ok(); };
                let r = match &goal { Some(g) => l.obiettivo(&mut msgs, g, &mut dire), None => l.vai(&mut msgs, &mut dire) }.map(|f| if f.stop == "non riuscito" { format!("non riuscito:{i}") } else { f.stop });
                if let (Some(c), Some(prima)) = (copie, prima) { if let Some(dopo) = c.foto() { tx.send(Msg::Turno(Turno { prima, dopo })).ok(); } }
                r
            } else {
                sistema(mie, &mut msgs);
                if usati > m.ctx * 3 / 4 { sfoltisci(&mut msgs); }
                sv.chat(&solo_testo(&msgs), None, &if modelli::tetto(livello) > 0 { json!({"reasoning_budget_tokens": 16384}) } else { json!({}) }, &mut |p| pezzo(p)).map(|r| {
                    if !r.text.trim().is_empty() { let mut a = json!({"role": "assistant", "content": r.text}); if !r.think.is_empty() { a["reasoning_content"] = json!(r.think); } msgs.push(a); }
                    let f = if r.finish == "interrotto" { "interrotto" } else if r.finish == "ripetizione" { "ciclo infinito" } else if r.finish == "length" { "risposta tagliata" } else if r.text.trim().is_empty() { "risposta vuota" } else { "finito" };
                    tx.send(Msg::Passo(Box::new(r))).ok(); f.to_string()
                })
            };
            tx.send(Msg::Fine(msgs, r)).ok();
        });
    }

    fn chiudi_pensiero(&mut self) {
        if let Some(Blocco { tipo: Tipo::Pensiero { secs, da, .. }, cache }) = self.blocchi.last_mut() { if secs.is_none() { *secs = Some(da.elapsed().as_secs_f64()); *cache = None; } }
    }
    fn arriva(&mut self, stato: &str) {
        if let Some(l) = &mut self.lavoro { if l.stato != stato { if l.stato.split(',').next() != stato.split(',').next() { l.conti.clear(); } l.stato = stato.into(); } }
    }

    fn ricevi(&mut self, m: Msg) {
        match m {
            Msg::Pensiero(s) => {
                self.arriva(tr!("pensa", "thinks"));
                match self.blocchi.last_mut() {
                    Some(Blocco { tipo: Tipo::Pensiero { testo, secs: None, .. }, cache }) => { testo.push_str(&s); *cache = None; }
                    _ => self.metti(Tipo::Pensiero { testo: s, da: Instant::now(), secs: None }),
                }
            }
            Msg::Testo(s) => {
                self.arriva(tr!("scrive", "writes")); self.chiudi_pensiero();
                match self.blocchi.last_mut() {
                    Some(Blocco { tipo: Tipo::Testo(t), cache }) => { t.push_str(&s); *cache = None; }
                    _ => if !s.trim().is_empty() { self.metti(Tipo::Testo(s)) },
                }
            }
            Msg::Argomenti(n, s) => {
                self.chiudi_pensiero();
                if let Some(l) = &mut self.lavoro { l.righe += s.matches("\\n").count(); }
                let r = self.lavoro.as_ref().map(|l| l.righe).unwrap_or(0);
                let v = disegno::verbo(&n);
                self.arriva(&if r > 2 && (n == "write" || n == "edit") { tr!("{v}, {r} righe", "{v}, {r} lines",) } else { v.into() });
            }
            Msg::Chiama(c) => {
                self.chiudi_pensiero();
                let args = serde_json::from_str(&c.args).or_else(|_| serde_json::from_str(&api::fix_json(&c.args))).unwrap_or(json!({}));
                if let Some(l) = &mut self.lavoro { l.stato = disegno::verbo(&c.name).into(); l.conti.clear(); l.righe = 0; }
                self.metti(Tipo::Strumento { nome: c.name, args, esito: None });
            }
            Msg::Esito(o) => {
                if let Some(Blocco { tipo: Tipo::Strumento { esito, .. }, cache }) = self.blocchi.last_mut() { *esito = Some(o); *cache = None; }
                if let Some(l) = &mut self.lavoro { l.stato = tr!("aspetta il modello", "waiting for the model").into(); }
            }
            Msg::Passo(r) => {
                self.chiudi_pensiero();
                if r.ptok > 0 { self.usati = r.ptok + r.ctok; }
                if let Some(l) = self.lavoro.as_mut().filter(|_| r.ctok > 0) { // a step stopped halfway has no counts
                    l.passi += 1; l.scritti += r.ctok; l.conti.clear();
                    let p = r.rtok.min(r.ctok); l.pensati.0 += p; l.pensati.1 += r.sec_pensa; l.detti.0 += r.ctok - p; l.detti.1 += r.sec_scrive;
                    if r.gen_tps > 0.0 { l.sec_scritti += r.ctok as f64 / r.gen_tps; } // average over all steps, not only the last one
                    let mut s = tr!("{} · {} scritti · primo token {}", "{} · {} written · first token {}", velocita_finale(l.pensati, l.detti, if l.sec_scritti > 0.0 { l.scritti as f64 / l.sec_scritti } else { 0.0 }), disegno::migliaia(l.scritti), disegno::secondi(r.ttft));
                    if l.passi > 1 { s.push_str(&tr!(" · {} passi", " · {} steps", l.passi)); }
                    l.stato = tr!("aspetta il modello", "waiting for the model").into(); l.conto = s;
                }
            }
            Msg::Conta(v, t, n) => if let Some(l) = self.lavoro.as_mut().filter(|l| v.ptr_eq(&Arc::downgrade(&l.vivo))) {
                if l.conti.back().is_some_and(|x| n < x.1) { l.conti.clear(); } // new request: the engine starts from zero
                l.conti.push_back((t, n)); while l.conti.len() > 2 && t - l.conti[1].0 >= Duration::from_secs(2) { l.conti.pop_front(); }
            },
            Msg::Nota(n) => { self.chiudi_pensiero(); self.metti(Tipo::Nota(n)); }
            Msg::Controllo(e) => { let t = e.riga(); if !t.is_empty() { self.chiudi_pensiero(); self.metti(Tipo::Controllo { male: e.rotto(), testo: t }); } }
            Msg::Avviso(t, forte) => { self.chiudi_pensiero(); if forte { scala::notifica("Tizzone", &t); } self.metti(Tipo::Nota(t)); }
            Msg::Guida(g) => { self.chiudi_pensiero(); self.metti(Tipo::Utente(g)); }
            Msg::Chiedi(call, tx) => { self.scorri = 0; if self.lavoro.as_ref().is_some_and(|l| l.da.elapsed() > Duration::from_secs(20)) { scala::notifica(tr!("Tizzone aspetta te", "Tizzone is waiting for you"), disegno::verbo(&call.name)); } self.chiede = Some(Domanda { call, tx, perche: false }); if let Some(l) = &mut self.lavoro { l.stato = tr!("aspetta te", "waiting for you").into(); } }
            Msg::Turno(t) => if t.prima != t.dopo { self.turni.push(t) },
            Msg::Fine(m, r) => {
                let resti = self.lavoro.as_ref().map(|l| std::mem::take(&mut *l.guida.lock().unwrap())).unwrap_or_default();
                if !resti.is_empty() && self.scritto.is_empty() { self.scritto = resti.join("\n").chars().collect(); self.cur = self.scritto.len(); }
                self.chiede = None; self.obiettivo = None; self.msgs = m; self.accesi = self.parco.lock().unwrap().elenco().into_iter().filter(|v| v.acceso).map(|v| v.nome).collect(); self.chiudi_pensiero();
                if let Some(l) = self.lavoro.take().filter(|l| l.passi > 0 && l.scritti > 0) {
                    if l.da.elapsed() > Duration::from_secs(60) && r.as_ref().is_ok_and(|s| s == "finito") { scala::notifica(tr!("Tizzone ha finito", "Tizzone is done"), &tr!("in {}", "in {}", disegno::secondi(l.da.elapsed().as_secs_f64()))); }
                    self.metti(Tipo::Stat(format!("{} · {}", l.conto, disegno::secondi(l.da.elapsed().as_secs_f64())))); }
                let perche = match &r {
                    Ok(s) if s == "finito" => None,
                    Ok(s) => Some(match s.as_str() {
                        "interrotto" => tr!("fermato", "stopped").to_string(), "risposta tagliata" => tr!("la risposta è stata tagliata dal limite di lunghezza", "the answer was cut by the length limit").into(), "risposta vuota" => tr!("il modello non ha risposto niente: riprova", "the model answered nothing: try again").into(),
                        "ciclo infinito" => tr!("si è fermato: ripeteva sempre la stessa azione", "stopped: it kept repeating the same action").into(), "limite di passi" => tr!("si è fermato dopo 40 passi: scrivi \"continua\" per proseguire", "stopped after 40 steps: type \"continue\" to go on").into(),
                        x if x.starts_with("non riuscito") => tr!("non ci sono riuscito: dimmi tu come vuoi procedere", "it did not work out: tell me how to go on").into(),
                        x => tr!("si è fermato: {x}", "stopped: {x}",) }),
                    Err(e) => Some(tr!("errore: {e}", "error: {e}",)),
                };
                if let Some(p) = perche { self.metti(if r.is_err() { Tipo::Errore(p) } else { Tipo::Nota(p) }); }
                if r.is_err() && modelli::acceso().is_none() { self.acceso = None; self.metti(Tipo::Errore(tr!("il modello non risponde più: riaccendilo con /modello", "the model no longer answers: start it again with /model").into())); }
                // without an answer the question leaves the history: two questions in a row confuse models. Arrow up brings it back
                if self.msgs.last().is_some_and(|u| u["role"] == "user") {
                    self.msgs.pop(); self.avvisa(tr!("↑ richiama la domanda", "↑ brings the question back"));
                } else if self.msgs.last().is_some_and(|u| u["role"] == "tool") { self.msgs.push(json!({"role": "assistant", "content": "(interrotto)"})); }
                sessioni::salva(&self.sess, &self.dir, &self.msgs);
            }
            Msg::Acceso(i, giro, r) => {
                if self.carico.as_ref().is_none_or(|c| c.giro != giro) { return; }
                let s = self.carico.take().unwrap().da.elapsed().as_secs_f64();
                let n = MODELLI[i].nome;
                match r { Ok(_) => { self.acceso = Some(i); self.avvisa(&tr!("{n} acceso in {}", "{n} started in {}", disegno::secondi(s))); }
                    Err(e) => self.metti(Tipo::Errore(tr!("{n} non si è acceso.\n{e}", "{n} did not start.\n{e}",))) }
            }
            Msg::Spento(r) => { self.spengo = false; match r { Ok(()) => self.avvisa(tr!("spento, la scheda video è libera", "off, the graphics card is free")), Err(e) => self.metti(Tipo::Errore(tr!("non riesco a spegnerlo: {e}", "cannot stop it: {e}",))) } }
            Msg::Trovato(a) => { self.cerco = false; if self.carico.is_none() { self.acceso = a; if let Some(l) = a.and_then(|i| sessioni::pref("ragiona")[MODELLI[i].nome].as_str().map(String::from)) { self.pensa = l; } if a.is_none() && self.scelta.is_none() { self.scegli(); } } }
        }
    }

    fn inserisci(&mut self, s: &str) { for c in testo::pulisci(&s.replace("\r\n", "\n").replace('\r', "\n")).chars() { self.scritto.insert(self.cur, c); self.cur += 1; } self.menu = 0; }

    fn copia(&mut self, t: &str) {
        let n = t.chars().count();
        self.avvisa(&if copia::copia(t) { tr!("copiato: {}", "copied: {}", if n == 1 { tr!("1 carattere", "1 character").into() } else { tr!("{} caratteri", "{} characters", disegno::migliaia(n as u64)) }) } else { tr!("non riesco a copiare", "cannot copy").into() });
    }
    fn copia_sel(&mut self) {
        let (Some(v), Some((p, q))) = (self.vista, self.sel.as_ref().map(Sel::ordine)) else { return };
        let t = copia::estrai(&disegno::tutte(self, v.l), p, q);
        if !t.trim().is_empty() { self.copia(&t); }
    }
    /// From a point on screen to a point in the conversation. Above and below the area the nearest line counts.
    fn punto(&self, v: &Vista, m: (u16, u16)) -> (usize, usize) {
        let h = v.r.height as usize; let da = v.n.saturating_sub(h + self.scorri);
        let y = (m.1.saturating_sub(v.r.y) as usize).min(h.saturating_sub(1));
        ((da + y).min(v.n.saturating_sub(1)), m.0.saturating_sub(v.r.x) as usize)
    }
    fn mouse(&mut self, m: MouseEvent) {
        match m.kind {
            MouseEventKind::ScrollUp => self.scorri += 3,
            MouseEventKind::ScrollDown => self.scorri = self.scorri.saturating_sub(3),
            MouseEventKind::Down(MouseButton::Left) => {
                self.sel = None;
                let Some(v) = self.vista.filter(|v| v.r.contains((m.column, m.row).into()) && ((m.row - v.r.y) as usize) < v.n) else { return };
                let dove = self.punto(&v, (m.column, m.row));
                let volte = match &self.clic { Some(c) if c.dove == dove && c.quando.elapsed() < Duration::from_millis(400) => c.volte % 3 + 1, _ => 1 };
                self.clic = Some(Clic { quando: Instant::now(), dove, volte });
                let mut s = Sel { da: dove, a: dove, giu: volte == 1, mouse: (m.column, m.row), mosso: false, in_fondo: self.scorri == 0, blocchi: self.blocchi.len() };
                if volte > 1 {
                    let r = disegno::tutte(self, v.l);
                    if volte == 2 { let Some((x, y)) = r.get(dove.0).and_then(|r| copia::parola(r, dove.1)) else { return }; s.da.1 = x; s.a.1 = y; }
                    else { let (x, y) = copia::riga_intera(&r, dove.0); s.da = (x, 0); s.a = (y, usize::MAX - 1); }
                    s.mosso = true; self.sel = Some(s); self.copia_sel();
                } else { self.sel = Some(s); }
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                let Some(v) = self.vista else { return };
                let p = self.punto(&v, (m.column, m.row));
                if let Some(s) = self.sel.as_mut().filter(|s| s.giu) { s.mouse = (m.column, m.row); if p != s.da { s.mosso = true; } s.a = p; }
            }
            MouseEventKind::Up(MouseButton::Left) => {
                let Some(s) = self.sel.as_mut().filter(|s| s.giu) else { return };
                s.giu = false; s.blocchi = self.blocchi.len(); let (mosso, fondo) = (s.mosso, s.in_fondo);
                if mosso { self.copia_sel(); } else { self.sel = None; }
                if fondo && self.lavoro.is_some() { self.scorri = 0; } // goes back to following the answer as it arrives
            }
            _ => {}
        }
    }
    /// With the mouse held on the edge the conversation keeps scrolling.
    fn trascina(&mut self) {
        let (Some(v), Some(m)) = (self.vista, self.sel.as_ref().filter(|s| s.giu && s.mosso).map(|s| s.mouse)) else { return };
        let max = v.n.saturating_sub(v.r.height as usize); let prima = self.scorri;
        if m.1 <= v.r.y { self.scorri = (self.scorri + 1).min(max); } else if m.1 >= v.r.y + v.r.height { self.scorri = self.scorri.saturating_sub(1); }
        if prima != self.scorri { let p = self.punto(&v, m); if let Some(s) = &mut self.sel { s.a = p; s.in_fondo = false; } }
    }

    fn tasto(&mut self, k: KeyEvent) {
        let (ctrl, alt, mai) = (k.modifiers.contains(Mod::CONTROL), k.modifiers.contains(Mod::ALT), k.modifiers.contains(Mod::SHIFT));
        self.ultimo_tasto = Instant::now();
        // with highlighted text Ctrl+C copies, it does not stop or quit; any other key removes the highlight
        if let Some(s) = self.sel.take() { if ctrl && matches!(k.code, KeyCode::Char('c' | 'C')) && s.mosso { self.sel = Some(s); self.copia_sel(); self.sel = None; return; } }
        if ctrl && k.code == KeyCode::Char('c') {
            if self.lavoro.is_some() { self.ferma(); return; }
            if self.scelta.take().is_some() || self.elenco.take().is_some() || self.mcp.take().is_some() { return; }
            if self.istruisce.take().is_some() { self.scritto.clear(); self.cur = 0; return; }
            if !self.scritto.is_empty() { self.scritto.clear(); self.cur = 0; return; }
            if self.uscita.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) { self.fine = true; } else { self.uscita = Some(Instant::now()); self.avvisa(tr!("Ctrl+C ancora per uscire", "Ctrl+C again to quit")); }
            return;
        }
        match k.code { // always valid
            KeyCode::PageUp => { self.scorri += 12; return; }
            KeyCode::PageDown => { self.scorri = self.scorri.saturating_sub(12); return; }
            KeyCode::Char('o') if ctrl => { self.aperto = !self.aperto; return; }
            _ => {}
        }
        if self.chiede.as_ref().is_some_and(|d| !d.perche) {
            match k.code {
                KeyCode::Enter | KeyCode::Char('s' | 'y') => self.rispondi(Permesso::Si),
                KeyCode::Char('a') => { self.sempre = true; self.rispondi(Permesso::No(SEMPRE.into())); }
                KeyCode::Char('n') => if let Some(d) = &mut self.chiede { d.perche = true; self.scritto.clear(); self.cur = 0; },
                KeyCode::Esc => self.ferma(),
                _ => {}
            }
            return;
        }
        if self.chiede.is_some() && k.code == KeyCode::Esc { self.ferma(); return; }
        if self.chiede.is_some() && k.code == KeyCode::Enter && !alt && !mai { let t: String = self.scritto.iter().collect(); self.rispondi(Permesso::No(t.trim().into())); return; }
        if let Some((r, v)) = &mut self.mcp {
            let n = v.len().max(1);
            match k.code {
                KeyCode::Up => *r = (*r + n - 1) % n, KeyCode::Down | KeyCode::Tab => *r = (*r + 1) % n,
                KeyCode::Enter | KeyCode::Char(' ') => if let Some(x) = v.get(*r) { let mut p = self.parco.lock().unwrap(); p.gira(&x.nome); *v = p.elenco(); self.accesi = v.iter().filter(|v| v.acceso).map(|v| v.nome.clone()).collect(); },
                KeyCode::Esc => self.mcp = None, _ => {}
            }
            return;
        }
        if let Some(e) = &mut self.elenco {
            let n = e.voci.len();
            match k.code {
                KeyCode::Up => e.riga = (e.riga + n - 1) % n, KeyCode::Down | KeyCode::Tab => e.riga = (e.riga + 1) % n,
                KeyCode::Enter => { let mut e = self.elenco.take().unwrap(); let v = e.voci.swap_remove(e.riga); self.riprendi(v); }
                KeyCode::Esc => self.elenco = None, _ => {}
            }
            return;
        }
        if let Some(s) = &mut self.scelta {
            let n = MODELLI.len() + 1; // the last line is "off"
            match k.code {
                KeyCode::Up | KeyCode::Char('k') => { s.riga = (s.riga + n - 1) % n; self.sistema_pensa(); }
                KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => { s.riga = (s.riga + 1) % n; self.sistema_pensa(); }
                KeyCode::Left | KeyCode::Right => if let Some(m) = MODELLI.get(s.riga) {
                    s.pensa = if k.code == KeyCode::Left { s.pensa.saturating_sub(1) } else { (s.pensa + 1).min(m.livelli.len() - 1) };
                },
                KeyCode::Enter => { let r = s.riga; if let Some(m) = MODELLI.get(r) { self.pensa = m.livelli[s.pensa].into(); } self.scelta = None; if r < MODELLI.len() { if self.carico.is_some() { self.abbandona_carico(); } self.accendi(r) } else { self.spegni() } }
                KeyCode::Esc => self.scelta = None,
                _ => {}
            }
            return;
        }
        let np = self.proposte().len();
        match k.code {
            KeyCode::Esc => {
                if self.istruisce.take().is_some() { self.scritto.clear(); self.cur = 0; }
                else if self.lavoro.is_some() { self.ferma(); }
                else if self.carico.is_some() { self.spegni(); }
                else if np > 0 { self.scritto.clear(); self.cur = 0; }
                else { self.scorri = 0; }
            }
            KeyCode::Enter if alt || mai => self.inserisci("\n"),
            KeyCode::Char('j') if ctrl => self.inserisci("\n"),
            KeyCode::Enter => self.manda(),
            KeyCode::BackTab => self.cambia_modo(match self.modo { Modo::Chat => Modo::Conferma, Modo::Conferma => Modo::Libero, Modo::Libero => Modo::Chat }),
            KeyCode::Tab if np > 0 => { let c = self.proposte()[self.menu.min(np - 1)].0; self.scritto = format!("/{c}").chars().collect(); self.cur = self.scritto.len(); }
            KeyCode::Up if np > 0 => self.menu = (self.menu.min(np - 1) + np - 1) % np,
            KeyCode::Down if np > 0 => self.menu = (self.menu.min(np - 1) + 1) % np,
            KeyCode::Up | KeyCode::Down => self.su_giu(k.code == KeyCode::Up),
            KeyCode::Left if ctrl || alt => self.cur = self.parola(false),
            KeyCode::Right if ctrl || alt => self.cur = self.parola(true),
            KeyCode::Left => self.cur = self.cur.saturating_sub(1),
            KeyCode::Right => self.cur = (self.cur + 1).min(self.scritto.len()),
            KeyCode::Home => self.cur = self.inizio(self.cur),
            KeyCode::End => self.cur = self.fine_riga(self.cur),
            KeyCode::Char('a') if ctrl => self.cur = self.inizio(self.cur),
            KeyCode::Char('e') if ctrl => self.cur = self.fine_riga(self.cur),
            KeyCode::Char('u') if ctrl => { let a = self.inizio(self.cur); self.scritto.drain(a..self.cur); self.cur = a; }
            KeyCode::Char('w') if ctrl => { let a = self.parola(false); self.scritto.drain(a..self.cur); self.cur = a; }
            KeyCode::Backspace if ctrl || alt => { let a = self.parola(false); self.scritto.drain(a..self.cur); self.cur = a; }
            KeyCode::Backspace => if self.cur > 0 { self.cur -= 1; self.scritto.remove(self.cur); self.menu = 0; },
            KeyCode::Delete => if self.cur < self.scritto.len() { self.scritto.remove(self.cur); },
            KeyCode::Char(c) if !ctrl && !alt => self.inserisci(&c.to_string()),
            _ => {}
        }
    }
    fn ferma(&mut self) { if let Some(l) = &mut self.lavoro { l.ferma.tira(); l.stato = tr!("si ferma", "stopping").into(); } self.rispondi(Permesso::No(String::new())); }
    fn inizio(&self, p: usize) -> usize { self.scritto[..p].iter().rposition(|c| *c == '\n').map(|i| i + 1).unwrap_or(0) }
    fn fine_riga(&self, p: usize) -> usize { self.scritto[p..].iter().position(|c| *c == '\n').map(|i| p + i).unwrap_or(self.scritto.len()) }
    fn parola(&self, avanti: bool) -> usize {
        let (s, mut i) = (&self.scritto, self.cur);
        if avanti { while i < s.len() && s[i].is_whitespace() { i += 1; } while i < s.len() && !s[i].is_whitespace() { i += 1; } }
        else { while i > 0 && s[i - 1].is_whitespace() { i -= 1; } while i > 0 && !s[i - 1].is_whitespace() { i -= 1; } }
        i
    }
    /// Between the lines of the text; from the first or the last one it moves to the messages already sent.
    fn su_giu(&mut self, su: bool) {
        let a = self.inizio(self.cur); let col = self.cur - a;
        if su && a > 0 { let b = self.inizio(a - 1); self.cur = (b + col).min(a - 1); return; }
        let f = self.fine_riga(self.cur);
        if !su && f < self.scritto.len() { self.cur = (f + 1 + col).min(self.fine_riga(f + 1)); return; }
        if self.storia.is_empty() || (self.sfoglia.is_none() && (!su || !self.scritto.is_empty())) { return; }
        let i = match (self.sfoglia, su) { (None, _) => Some(self.storia.len() - 1), (Some(i), true) => Some(i.saturating_sub(1)), (Some(i), false) => (i + 1 < self.storia.len()).then_some(i + 1) };
        self.sfoglia = i; self.scritto = i.map(|i| self.storia[i].chars().collect()).unwrap_or_default(); self.cur = self.scritto.len();
    }
}

/// Internal answer: "yes, and do not ask again in this conversation".
const SEMPRE: &str = "\u{1}sempre";

/// What a chat without tools needs: questions and answers, no calls or results.
fn solo_testo(m: &[Value]) -> Vec<Value> {
    let mut o: Vec<Value> = vec![];
    for x in m {
        let (r, t) = (x["role"].as_str().unwrap_or(""), x["content"].as_str().unwrap_or(""));
        if !matches!(r, "user" | "assistant" | "system") || t.trim().is_empty() { continue; }
        match o.last_mut().filter(|u| u["role"] == r) { Some(u) => { let s = format!("{}\n\n{t}", u["content"].as_str().unwrap_or("")); u["content"] = json!(s); } None => { let mut n = json!({"role": r, "content": t}); if let Some(p) = x["reasoning_content"].as_str() { n["reasoning_content"] = json!(p); } o.push(n) } }
    }
    o
}
/// Context almost full: drop the older half, cutting only where a question starts.
fn sfoltisci(m: &mut Vec<Value>) {
    let a = (m.first().is_some_and(|x| x["role"] == "system")) as usize;
    if let Some(k) = (m.len() / 2..m.len()).find(|&i| i > a && m[i]["role"] == "user") { m.drain(a..k); }
}

fn schermo(su: bool) {
    use event::*;
    let mut o = std::io::stdout();
    if su { terminal::enable_raw_mode().ok(); execute!(o, terminal::EnterAlternateScreen, EnableMouseCapture, EnableBracketedPaste, PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)).ok(); }
    else { execute!(o, PopKeyboardEnhancementFlags, DisableBracketedPaste, DisableMouseCapture, terminal::LeaveAlternateScreen, ratatui::crossterm::cursor::Show).ok(); terminal::disable_raw_mode().ok(); }
}

pub fn apri(dir: PathBuf) -> Result<(), String> {
    let dir = dir.canonicalize().map_err(|e| format!("{}: {e}", dir.display()))?;
    let vecchio = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| { schermo(false); vecchio(i); }));
    schermo(true);
    let mut a = App::new(dir);
    if let Err(e) = crate::tools::recinto() { a.metti(Tipo::Nota(e)); }
    let r = giro(&mut a);
    schermo(false);
    a.ferma();
    if let Some(l) = a.lavoro.take() { // waits until the conversation is saved
        let t = Instant::now(); a.lavoro = Some(l);
        while a.lavoro.is_some() && t.elapsed() < Duration::from_secs(4) { if let Ok(m) = a.rx.recv_timeout(Duration::from_millis(200)) { a.ricevi(m); } }
    }
    if a.carico.is_some() { a.abbandona_carico(); modelli::spegni().ok(); }
    if let Some(i) = a.acceso { println!("{}", tr!("{} resta acceso. Per spegnerlo: tizzone stop", "{} stays on. To stop it: tizzone stop", MODELLI[i].nome)); }
    r.map_err(|e| e.to_string())
}

fn giro(a: &mut App) -> std::io::Result<()> {
    let mut t = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(std::io::stdout()))?;
    let tx = a.tx.clone(); std::thread::spawn(move || { tx.send(Msg::Trovato(modelli::acceso())).ok(); });
    while !a.fine {
        while let Ok(m) = a.rx.try_recv() { a.ricevi(m); }
        if a.avviso.as_ref().is_some_and(|x| x.1.elapsed() > Duration::from_secs(5)) { a.avviso = None; }
        a.trascina();
        t.draw(|f| disegno::tutto(f, a))?;
        // it animates only when needed: when idle, after a minute, the flame rests
        let vivo = a.sel.as_ref().is_some_and(|s| s.giu) || a.lavoro.is_some() || a.carico.is_some() || a.spengo || a.cerco || (a.blocchi.is_empty() && a.ultimo_tasto.elapsed() < Duration::from_secs(60));
        if event::poll(Duration::from_millis(if vivo { 60 } else { 400 }))? {
            loop {
                match event::read()? {
                    Event::Key(k) if k.kind != KeyEventKind::Release => a.tasto(k),
                    Event::Paste(s) if a.scelta.is_none() && a.elenco.is_none() && a.mcp.is_none() && a.chiede.as_ref().is_none_or(|d| d.perche) => a.inserisci(&s),
                    Event::Mouse(m) => a.mouse(m),
                    _ => {}
                }
                if a.fine || !event::poll(Duration::ZERO)? { break; }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod t {
    use super::*;
    #[test] fn chat_dopo_agente() {
        let m = vec![json!({"role":"system","content":"s"}), json!({"role":"user","content":"a"}), json!({"role":"assistant","content":"","tool_calls":[]}), json!({"role":"tool","content":"x"}), json!({"role":"assistant","content":"b"}), json!({"role":"user","content":"c"})];
        assert_eq!(solo_testo(&m).iter().map(|x| x["content"].as_str().unwrap()).collect::<String>(), "sabc");
    }
    #[test] fn velocita_separate() {
        assert_eq!(velocita_finale((3492, 22.8), (2456, 18.6), 143.8), tr!("pensa 153 · scrive 132 tok/s", "thinks 153 · writes 132 tok/s"));
        assert_eq!(velocita_finale((0, 0.0), (500, 4.0), 125.0), "125 tok/s");
        assert_eq!(velocita_finale((900, 5.0), (8, 0.01), 180.0), "180 tok/s");
    }
    #[test] fn sfoltisce_su_una_domanda() {
        let mut m = vec![json!({"role":"system"})]; for _ in 0..5 { m.push(json!({"role":"user"})); m.push(json!({"role":"assistant"})); }
        sfoltisci(&mut m); assert_eq!((m[0]["role"].as_str(), m[1]["role"].as_str()), (Some("system"), Some("user"))); assert!(m.len() < 8);
    }
}
