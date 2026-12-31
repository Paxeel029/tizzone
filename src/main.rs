#[macro_use]
mod lingua;
mod agent; mod api; mod mcp; mod modelli; mod scala; mod sessioni; mod skill; mod tools; mod tui; mod verifica;
use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;

const HELP: (&str, &str) = ("tizzone: un agente da terminale per Mistral 5 Nano sul tuo computer
  tizzone [CARTELLA]                              apre l'interfaccia
  tizzone agent [opzioni] [--dir CARTELLA] \"compito\"   lavora sui file di una cartella, senza interfaccia
  tizzone chat  [opzioni]                         conversazione semplice
  tizzone check CARTELLA \"richiesta\" FILE...      solo il controllo automatico
  tizzone mcp [NOME]                              programmi collegabili
  tizzone start | stop                            accende o spegne il server (config.json)
opzioni: --server 127.0.0.1:8080  --model NOME  --think low|high|max  --opts JSON  --ctx 65536  --steps 40  --net
         --ladder check,fix,restart,review,squad (di base: check,fix,restart)", "tizzone: a terminal agent for Mistral 5 Nano on your own computer
  tizzone [FOLDER]                                opens the interface
  tizzone agent [options] [--dir FOLDER] \"task\"    works on the files of a folder, no interface
  tizzone chat  [options]                         plain conversation
  tizzone check FOLDER \"request\" FILE...          only the automatic check
  tizzone mcp [NAME]                              programs that can be connected
  tizzone start | stop                            starts or stops the server (config.json)
options: --server 127.0.0.1:8080  --model NAME  --think low|high|max  --opts JSON  --ctx 65536  --steps 40  --net
         --ladder check,fix,restart,review,squad (default: check,fix,restart)");

struct Args(Vec<String>);
impl Args {
    fn val(&mut self, k: &str) -> Option<String> { let i = self.0.iter().position(|a| a == k)?; if i + 1 >= self.0.len() { eprintln!("{} {k}", tr!("manca il valore di", "missing value for")); std::process::exit(2); } self.0.remove(i); Some(self.0.remove(i)) }
    fn flag(&mut self, k: &str) -> bool { self.0.iter().position(|a| a == k).map(|i| self.0.remove(i)).is_some() }
}
fn esci(r: Result<(), String>) { if let Err(e) = r { eprintln!("{}: {e}", tr!("errore", "error")); std::process::exit(1); } }

fn main() {
    let mut a = Args(std::env::args().skip(1).collect());
    // without a command the interface opens, in this folder or in the given one
    use std::io::IsTerminal;
    let cartella = match a.0.as_slice() { [] => Some(PathBuf::from(".")), [d] if std::path::Path::new(d).is_dir() => Some(PathBuf::from(d)), _ => None };
    if let Some(d) = cartella.filter(|_| std::io::stdout().is_terminal() && std::io::stdin().is_terminal()) { return esci(tui::apri(d)); }
    if a.flag("--version") || a.flag("-V") { println!("tizzone {}", env!("CARGO_PKG_VERSION")); return; }
    if a.0.is_empty() || a.flag("--help") || a.flag("-h") { println!("{}", lingua::due(HELP)); return; }
    let mode = a.0.remove(0);
    match mode.as_str() {
        "mcp" => { // starts one server and shows what the model will see
            let mut p = mcp::Parco::leggi(); let n = a.0.first().cloned().unwrap_or_default();
            if !p.accendi(&n) { for v in p.elenco() { println!("{:<12} {}", v.nome, v.cosa); } return; }
            for e in p.prepara(&Default::default(), std::path::Path::new(".")) { println!("{e}"); }
            if let Some(s) = p.schema() { println!("{}", s["function"]["description"].as_str().unwrap_or("")); }
            if let Some(t) = a.0.get(1) { println!("---\n{}", p.chiama(&api::Call { id: "1".into(), name: t.clone(), args: a.0.get(2).cloned().unwrap_or("{}".into()) }, &Default::default(), 3000)); }
            return;
        }
        "_start" => { if let Err(e) = modelli::avvia() { println!("{e}"); std::process::exit(1); } return; } // the interface reads the output
        "start" => return esci(modelli::avvia()),
        "stop" => return esci(modelli::spegni().map(|_| println!("{}", tr!("server spento", "server stopped")))),
        "check" => {
            let bx = tools::Box_ { root: PathBuf::from(a.0.first().cloned().unwrap_or(".".into())).canonicalize().unwrap_or(".".into()), net: false, timeout: 60, max_out: 4000, ferma: Default::default(), sola_lettura: false, tmp: None };
            let e = verifica::prova(&bx, a.0.get(2..).unwrap_or(&[]), a.0.get(1).map(String::as_str).unwrap_or("")); println!("{} {}", if e.rotto() { "BROKEN" } else if e.fatto.is_empty() { "UNKNOWN" } else { "OK" }, e.riga());
            if e.rotto() { std::process::exit(1); } return;
        }
        _ => {}
    }
    let mut extra: Value = serde_json::from_str(modelli::MODELLI[0].opts).unwrap();
    if let Some(s) = a.val("--opts") { match serde_json::from_str::<Value>(&s) { Ok(Value::Object(o)) => for (k, v) in o { extra[k] = v; }, _ => { eprintln!("--opts: invalid JSON"); std::process::exit(2); } } }
    let think = a.val("--think").unwrap_or("high".into()); extra["reasoning_effort"] = json!(think);
    let ctx = a.val("--ctx").and_then(|s| s.parse().ok()).or(modelli::conf("context").as_u64()).unwrap_or(65536);
    let steps = a.val("--steps").and_then(|s| s.parse().ok()).unwrap_or(40);
    if let Some(s) = a.val("--server") { std::env::set_var("TIZZONE_SERVER", s); }
    let (net, addr) = (a.flag("--net"), modelli::indirizzo());
    let model = a.val("--model").unwrap_or_else(modelli::nome_sul_server);
    let sv = api::Server { addr, model, extra, timeout: 900, ferma: Default::default() };
    esci(match mode.as_str() {
        "chat" => chat(&sv, ctx),
        "agent" => if let Err(e) = tools::recinto() { Err(e) } else { let d = PathBuf::from(a.val("--dir").unwrap_or(".".into())); let g = a.val("--ladder").unwrap_or("check,fix,restart".into()); one(&sv, d, net, ctx, steps, &think, scala::Gradini::leggi(&g), a.0.join(" ")) }
        _ => Err(lingua::due(HELP).into()),
    });
}

fn show() -> impl FnMut(&str, bool) { let mut dim = false; move |s, t| { if t != dim { print!("{}", if t { "\x1b[2m" } else { "\x1b[0m\n" }); dim = t; } print!("{s}"); std::io::stdout().flush().ok(); } }

fn pezzo(p: api::Pezzo, sh: &mut dyn FnMut(&str, bool)) { match p { api::Pezzo::Testo(s) => sh(s, false), api::Pezzo::Pensiero(s) => sh(s, true), _ => {} } }

fn stats(r: &api::Reply) { println!("\x1b[0m\n\x1b[2m[{} tokens read at {:.0}/s, {} written at {:.1}/s, first token {:.2}s, total {:.1}s]\x1b[0m", r.ptok - r.cached.min(r.ptok), r.read_tps, r.ctok, r.gen_tps, r.ttft, r.total); }

fn chat(sv: &api::Server, ctx: u64) -> Result<(), String> {
    let mut m: Vec<Value> = vec![];
    println!("{} @ {} (Ctrl+D)", sv.model, sv.addr);
    loop {
        print!("\n> "); std::io::stdout().flush().ok();
        let mut l = String::new();
        if std::io::stdin().read_line(&mut l).map_err(|e| e.to_string())? == 0 { println!(); return Ok(()); }
        if l.trim().is_empty() { continue; }
        m.push(json!({"role":"user","content":l.trim_end()}));
        let mut sh = show();
        match sv.chat(&m, None, &json!({}), &mut |p| pezzo(p, &mut sh)) {
            Ok(r) => { stats(&r); m.push(json!({"role":"assistant","content":r.text})); if r.ptok + r.ctok > ctx * 3 / 4 && m.len() > 6 { let n = m.len() / 2 & !1; m.drain(..n); println!("[context almost full: oldest messages dropped]"); } }
            Err(e) => { m.pop(); eprintln!("\x1b[0merror: {e}"); }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn one(sv: &api::Server, dir: PathBuf, net: bool, ctx: u64, steps: usize, pensa: &str, gradini: scala::Gradini, task: String) -> Result<(), String> {
    if task.trim().is_empty() { return Err(tr!("manca il compito", "missing task").into()); }
    let dir = dir.canonicalize().map_err(|e| e.to_string())?;
    let tmp = tools::Provvisoria::nuova();
    let bx = tools::Box_ { root: dir.clone(), net, timeout: 120, max_out: 8000, ferma: sv.ferma.clone(), sola_lettura: false, tmp: tmp.as_ref().map(|t| t.0.clone()) };
    let mut m = vec![json!({"role":"system","content":agent::system()}), json!({"role":"user","content":task})];
    let copie = if gradini.controllo { sessioni::Copie::apri(&dir) } else { None }; let prima = copie.as_ref().and_then(|c| c.foto());
    if gradini.controllo && prima.is_none() { return Err(tr!("cartella troppo grande per il controllo automatico", "folder too big for the automatic check").into()); }
    let l = scala::Lavoro { sv, bx: &bx, lim: agent::Limits { steps, ctx, secs: 3600.0, pensa: modelli::tetto(pensa), ..Default::default() }, gradini, richiesta: task, cambiati: &|| match (&copie, &prima) { (Some(c), Some(p)) => c.cambiati(p), _ => vec![] } };
    let (mut sh, mut ultimo) = (show(), None);
    let f = l.vai(&mut m, &mut |t| match t {
        scala::Tappa::Agente(agent::Ev::Pezzo(p)) => pezzo(p, &mut sh),
        scala::Tappa::Agente(agent::Ev::Esito(c, out)) => sh(&format!("\n· {} {}\n{}\n", c.name, tools::clip(&c.args, 160), tools::clip(out, 300)), true),
        scala::Tappa::Agente(agent::Ev::Passo(r)) => ultimo = Some(r.clone()),
        scala::Tappa::Agente(_) => {}
        scala::Tappa::Controllo(e) => sh(&format!("\n[{}]\n", e.riga()), true),
        scala::Tappa::Avviso { testo, .. } => sh(&format!("\n[{testo}]\n"), true),
    })?;
    if let Some(l) = &ultimo { stats(l); }
    println!("[{} steps, {} tokens written, rung {}: {}]", f.passi, f.tok, f.gradino, umano(&f.stop));
    if f.stop == "finito" { Ok(()) } else { Err(f.esito.map(|e| e.riga()).filter(|r| !r.is_empty()).unwrap_or(umano(&f.stop).into())) }
}

/// The internal outcomes, readable.
fn umano(s: &str) -> &str {
    match s { "finito" => tr!("finito", "done"), "limite di passi" => tr!("limite di passi", "step limit"), "limite di tempo" => tr!("limite di tempo", "time limit"), "interrotto" => tr!("interrotto", "interrupted"), "ciclo infinito" => tr!("ciclo infinito", "endless loop"), "risposta tagliata" => tr!("risposta tagliata", "answer cut"), "risposta vuota" => tr!("risposta vuota", "empty answer"), x if x.starts_with("non riuscito") => tr!("non riuscito", "not solved"), x => x }
}
