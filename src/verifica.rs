//! "Done" is decided by the program: it looks at the changed files and really tries them. What it cannot try, it says.
use crate::tools::Box_;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

#[derive(Default, Clone, Debug)]
pub struct Esito {
    /// To fix: described the way the model needs it.
    pub problemi: Vec<String>,
    /// Ugly but not broken.
    pub difetti: Vec<String>,
    /// What was tried, for the user.
    pub fatto: Vec<String>,
    /// What could not be tried.
    pub ignoto: Vec<String>,
    /// It works, but there is almost certainly a slip here.
    pub ritocchi: Vec<String>,
    pub foto: Option<PathBuf>,
}
impl Esito {
    pub fn rotto(&self) -> bool { !self.problemi.is_empty() }
    /// The same fault is recognized even if lines and numbers change.
    pub fn firma(&self) -> String { self.problemi.iter().map(|p| p.chars().filter(|c| c.is_alphabetic()).take(140).collect::<String>()).collect::<Vec<_>>().join("|") }
    pub fn riga(&self) -> String {
        let mut p = vec![];
        if self.rotto() { p.push(tr!("non va: {}", "broken: {}", self.problemi.iter().map(|x| ita(x)).collect::<Vec<_>>().join("; "))); }
        else if !self.fatto.is_empty() { p.push(tr!("controllato: {}", "checked: {}", self.fatto.join(", "))); }
        if !self.difetti.is_empty() { p.push(format!("da migliorare: {}", self.difetti.join("; "))); }
        if !self.ignoto.is_empty() { p.push(tr!("non verificato: {}", "not verified: {}", self.ignoto.join(", "))); }
        p.join(" · ")
    }
}

/// Problems are written in English for the model: here the first line, in the user's language.
pub fn ita(p: &str) -> String {
    let r = p.lines().collect::<Vec<_>>(); let mut s = r.first().copied().unwrap_or("").to_string();
    for (a, b) in [("the page freezes the browser (endless loop or far too much work per frame)", tr!("la pagina blocca il browser", "the page freezes the browser")), ("the image is blank or not valid SVG", tr!("l'immagine è vuota o non è un SVG valido", "the image is empty or not a valid SVG")), ("the page opens but shows nothing at all", tr!("la pagina si apre ma è vuota", "the page opens but is empty")),
        ("the game does not start or react: the screen never changes after clicking and pressing Space, Enter and arrows", tr!("il gioco non parte o non risponde ai comandi", "the game does not start or ignores the controls")), ("when opened in a browser: ", tr!("all'apertura: ", "when opened: ")), ("errors while using the page: ", tr!("errori durante l'uso: ", "errors while using it: ")),
        (" does not parse:", tr!(" ha un errore di sintassi", " has a syntax error")), (" does not build with sculta:", tr!(" non si costruisce con Sculta", " does not build with Sculta")), ("The project check ", tr!("il tuo controllo ", "your check ")), (" failed with exit ", tr!(" è fallito con codice ", " failed with code ")), (" failed (exit ", tr!(" fallito (codice ", " failed (code ")),
        ("you stopped without finishing or answering", tr!("si è fermato senza finire", "it stopped before finishing")), ("your last answer was cut off before the end", tr!("la risposta è stata tagliata", "the answer was cut")), ("you ran out of steps going around in circles; the work is not finished", tr!("ha girato a vuoto senza finire", "it went in circles without finishing"))] { s = s.replace(a, b); }
    if s.ends_with(')') || s.ends_with(':') || s.contains("errore di sintassi") || s.contains("syntax error") || s.contains("Sculta") { if let Some(u) = r.iter().rev().find(|l| l.contains("Error") || l.contains("FAILED") || l.starts_with("error")) { s = format!("{}: {}", s.trim_end_matches(':'), u.trim()); } }
    s.chars().take(190).collect()
}

fn est(f: &str) -> &str { Path::new(f).extension().and_then(|x| x.to_str()).unwrap_or("") }
fn coda(s: &str, n: usize) -> String { let k = s.chars().count(); if k <= n { s.trim().into() } else { format!("...{}", s.chars().skip(k - n).collect::<String>().trim()) } }

/// `cambiati`: relative paths of the touched files. `richiesta` helps to tell whether it is a game or an animation.
pub fn prova(bx: &Box_, cambiati: &[String], richiesta: &str) -> Esito {
    let mut e = Esito::default();
    let c: Vec<&String> = cambiati.iter().filter(|f| bx.root.join(f).is_file()).collect();
    if cambiati.is_empty() { return e; }
    // the user's command counts more than everything
    if let Some(cmd) = std::fs::read_to_string(bx.root.join("TIZZONE.md")).ok().and_then(|t| t.lines().find_map(|l| l.trim().strip_prefix("check:").or(l.trim().strip_prefix("controllo:")).map(|x| x.trim().trim_matches('`').to_string()))).filter(|x| !x.is_empty()) {
        let (k, o) = bx.sh(&["bash", "-c", &cmd], 300);
        if k == 0 { e.fatto.push(format!("`{cmd}` riuscito")) } else { e.problemi.push(format!("The project check `{cmd}` failed with exit {k}:\n{}", coda(&o, 2500))) }
        return e;
    }
    let di = |x: &[&str]| c.iter().filter(|f| x.contains(&est(f))).map(|f| f.to_string()).collect::<Vec<_>>();
    // ---- code
    let sintassi = |v: Vec<String>, cmd: &dyn Fn(&str) -> Vec<String>, e: &mut Esito| for f in v {
        let a = cmd(&f); let (k, o) = bx.sh(&a.iter().map(String::as_str).collect::<Vec<_>>(), 30);
        if k == 0 { e.fatto.push(tr!("{f} scritto correttamente", "{f} parses",)) } else { e.problemi.push(format!("{f} does not parse:\n{}", coda(&o, 1200))) }
    };
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let py = di(&["py"]);
    sintassi(py.clone(), &|f| s(&["python3", "-c", "import ast,sys; ast.parse(open(sys.argv[1],encoding='utf-8').read(),sys.argv[1])", f]), &mut e);
    let js = di(&["js", "mjs", "cjs"]);
    sintassi(js.clone(), &|f| s(&["node", "--check", f]), &mut e);
    sintassi(di(&["json"]), &|f| s(&["python3", "-c", "import json,sys; json.load(open(sys.argv[1],encoding='utf-8'))", f]), &mut e);
    sintassi(di(&["sh", "bash"]), &|f| s(&["bash", "-n", f]), &mut e);
    // the error is at the beginning, then a long list follows
    for f in di(&["sculta"]) { let (k, o) = bx.sh(&["sculta", "eval", "--scene", "--no-strict", &f], 60); if k == 0 { e.fatto.push(tr!("{f} costruito", "{f} builds",)); } else if k == 127 { e.ignoto.push(tr!("{f} (Sculta non trovato)", "{f} (Sculta not found)",)); } else { e.problemi.push(format!("{f} does not build with sculta:\n{}", crate::tools::clip(o.trim(), 900))); } }
    let lancia = |nome: &str, a: &[&str], t: u64, e: &mut Esito| { let (k, o) = bx.sh(a, t); if k == 0 { e.fatto.push(tr!("{nome} riusciti", "{nome} passed",)); true } else { e.problemi.push(format!("{} failed (exit {k}):\n{}", a.join(" "), coda(&o, 2500))); false } };
    if !e.rotto() {
        if !py.is_empty() {
            let test = trova(&bx.root, &|n| (n.starts_with("test_") || n.ends_with("_test.py")) && n.ends_with(".py"));
            if test.is_empty() { e.ignoto.push(tr!("nessun test Python nella cartella", "no Python tests in the folder").into()); } else { lancia(tr!("test Python", "Python tests"), &["python3", "-m", "pytest", "-q", "-x", "--no-header", "-p", "no:cacheprovider"], 180, &mut e); }
        }
        if !js.is_empty() || !di(&["ts", "tsx", "jsx"]).is_empty() {
            let p: Value = std::fs::read_to_string(bx.root.join("package.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
            if p["scripts"]["test"].as_str().is_some_and(|t| !t.contains("no test specified")) { lancia(tr!("test JavaScript", "JavaScript tests"), &["npm", "test", "--silent"], 180, &mut e); }
        }
        if (!di(&["rs"]).is_empty() || c.iter().any(|f| f.ends_with("Cargo.toml"))) && bx.root.join("Cargo.toml").is_file() && lancia(tr!("compilazione e test Rust", "Rust build and tests"), &["cargo", "test", "--offline", "--quiet"], 300, &mut e) {}
    }
    // ---- letters of other alphabets that slipped into a Latin text
    let r = richiesta.to_lowercase();
    if !["giappon", "cines", "corean", "russ", "ucrain", "greco", "traduc", "kanji", "lingue", "japan", "chinese", "korean", "ukrain", "greek", "translat", "cyrillic", "language"].iter().any(|x| r.contains(x)) && !richiesta.chars().any(straniera) {
        for f in di(&["html", "htm", "svg", "md", "txt", "py", "js", "mjs", "json", "csv"]) {
            let t = std::fs::read_to_string(bx.root.join(&f)).unwrap_or_default();
            let v: Vec<String> = t.lines().enumerate().filter(|(_, l)| l.chars().any(straniera)).map(|(i, l)| format!("line {}: {}", i + 1, l.trim().chars().take(90).collect::<String>())).collect();
            if !v.is_empty() && v.len() <= 8 { e.ritocchi.push(format!("{f} has characters from another alphabet in the middle of the text, probably a slip:\n  {}", v.join("\n  "))); e.difetti.push(tr!("{f}: lettere di un altro alfabeto", "{f}: letters from another alphabet",)); }
        }
    }
    // ---- pages: the changed ones, or those next to a changed script or style
    let mut pag: BTreeSet<String> = di(&["html", "htm", "svg"]).into_iter().collect();
    if pag.is_empty() { for f in di(&["js", "mjs", "css"]) { let d = Path::new(&f).parent().unwrap_or(Path::new("")); for q in [d.join("index.html"), PathBuf::from("index.html")] { if bx.root.join(&q).is_file() { pag.insert(q.display().to_string()); break; } } } }
    if !pag.is_empty() {
        match Naso::apri(&bx.root) {
            Err(x) => e.ignoto.push(format!("{} ({x})", pag.iter().cloned().collect::<Vec<_>>().join(", "))),
            Ok(mut n) => for f in pag.iter().take(4) { if bx.ferma.tirata() { break; } n.guarda(f, richiesta, &mut e); },
        }
    }
    if let Some(f) = c.iter().find(|f| !["py", "js", "mjs", "cjs", "json", "sh", "bash", "rs", "toml", "html", "htm", "svg", "css", "md", "txt", "sculta", ""].contains(&est(f)) && !pag.contains(**f)) { if e.fatto.is_empty() { e.ignoto.push(tr!("{f}: non so come provarlo", "{f}: no way to check it",)); } }
    e
}

fn straniera(c: char) -> bool { matches!(c as u32, 0x400..=0x52F | 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xAC00..=0xD7AF | 0xE00..=0xE7F | 0x600..=0x6FF) }

fn trova(d: &Path, ok: &dyn Fn(&str) -> bool) -> Vec<PathBuf> {
    let (mut o, mut pila) = (vec![], vec![(d.to_path_buf(), 0)]);
    while let Some((d, p)) = pila.pop() { for x in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let n = x.file_name().to_string_lossy().into_owned();
        if x.path().is_dir() { if p < 4 && !n.starts_with('.') && !["node_modules", "target", "__pycache__", "venv"].contains(&n.as_str()) { pila.push((x.path(), p + 1)); } } else if ok(&n) { o.push(x.path()); }
    } }
    o
}

// ------------------------------------------------------------------ the hidden browser
/// Chromium without a window and without network, driven by its protocol over two pipes: no Node, no open ports.
struct Naso { k: Child, su: ChildStdin, giu: Receiver<Value>, id: u64, sess: String, eventi: Vec<Value> }
impl Drop for Naso { fn drop(&mut self) { self.k.kill().ok(); self.k.wait().ok(); } }

pub fn chrome() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CHROME").map(PathBuf::from).filter(|p| p.is_file()) { return Some(p); }
    let b = PathBuf::from(std::env::var_os("HOME")?).join(".cache/ms-playwright");
    let mut v: Vec<PathBuf> = std::fs::read_dir(b).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("chromium_headless_shell")).flat_map(|e| trova(&e.path(), &|n| n == "chrome-headless-shell")).collect();
    v.sort();
    v.pop().or_else(|| ["/opt/google/chrome/chrome", "/usr/lib/chromium/chromium", "/usr/lib64/chromium-browser/chromium-browser", "/usr/lib64/chromium-browser/headless_shell", "/opt/brave.com/brave/brave", "/usr/bin/chromium"].iter().map(PathBuf::from).find(|p| p.is_file()))
}

const VIA: &str = "gioca|inizi|start|avvia|play|comincia|via!";
impl Naso {
    fn apri(root: &Path) -> Result<Naso, String> {
        let c = chrome().ok_or(tr!("manca il browser di prova", "no test browser found"))?; let d = c.parent().unwrap();
        // fd 3 = commands, fd 4 = answers: the shell connects them and bwrap lets them through
        let mut k = Command::new("bash").args(["-c", "exec 3<&0 4>&1 </dev/null >/dev/null 2>&1; exec \"$@\"", "naso", "bwrap"]).args(crate::tools::sistema()).args(["--ro-bind-try", "/etc/ld.so.cache", "/etc/ld.so.cache", "--ro-bind-try", "/etc/fonts", "/etc/fonts", "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--tmpfs", "/home", "--ro-bind"])
            .arg(d).args(["/chrome", "--ro-bind"]).arg(root).args(["/w", "--unshare-all", "--die-with-parent", "--new-session", "--clearenv", "--setenv", "HOME", "/tmp", "--setenv", "PATH", "/usr/bin", "--"])
            .arg(format!("/chrome/{}", c.file_name().unwrap().to_string_lossy())).args(["--no-sandbox", "--remote-debugging-pipe", "--headless", "--hide-scrollbars", "--mute-audio", "--allow-file-access-from-files", "--disable-gpu", "--enable-unsafe-swiftshader", "--user-data-dir=/tmp/p", "about:blank"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
        let (su, r) = (k.stdin.take().unwrap(), k.stdout.take().unwrap());
        let (tx, giu) = channel();
        std::thread::spawn(move || { let mut r = BufReader::new(r); let mut b = vec![]; while r.read_until(0, &mut b).is_ok_and(|n| n > 0) { b.pop(); if let Ok(v) = serde_json::from_slice(&b) { if tx.send(v).is_err() { break; } } b.clear(); } });
        let mut n = Naso { k, su, giu, id: 0, sess: String::new(), eventi: vec![] };
        n.chiedi("Browser.getVersion", json!({}), 45.0)?;
        Ok(n)
    }
    fn chiedi(&mut self, m: &str, p: Value, secs: f64) -> Result<Value, String> {
        self.id += 1; let id = self.id;
        let mut q = json!({"id": id, "method": m, "params": p}); if !self.sess.is_empty() && !m.starts_with("Target.") { q["sessionId"] = json!(self.sess); }
        self.su.write_all(format!("{q}\0").as_bytes()).and_then(|_| self.su.flush()).map_err(|e| e.to_string())?;
        let fine = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            let v = self.giu.recv_timeout(fine.saturating_duration_since(Instant::now())).map_err(|_| tr!("il browser non risponde ({m})", "the browser does not answer ({m})",))?;
            if v["id"] == id { return if v["error"].is_object() { Err(v["error"]["message"].as_str().unwrap_or("error").into()) } else { Ok(v["result"].clone()) }; }
            self.nota(v);
        }
    }
    fn nota(&mut self, v: Value) {
        if v["method"] == "Page.javascriptDialogOpening" { self.id += 1; let q = json!({"id": self.id, "sessionId": self.sess, "method": "Page.handleJavaScriptDialog", "params": {"accept": true}}); self.su.write_all(format!("{q}\0").as_bytes()).ok(); }
        else if v["id"].is_null() && v["sessionId"] == self.sess.as_str() { self.eventi.push(v); }
    }
    fn aspetta(&mut self, secs: f64) { let f = Instant::now() + Duration::from_secs_f64(secs); while let Ok(v) = self.giu.recv_timeout(f.saturating_duration_since(Instant::now())) { self.nota(v); } }
    fn js(&mut self, s: &str) -> Value { self.chiedi("Runtime.evaluate", json!({"expression": s, "returnByValue": true, "awaitPromise": true, "timeout": 4000}), 8.0).map(|r| r["result"]["value"].clone()).unwrap_or(Value::Null) }
    /// Without the focus ring of the active button: otherwise a click already looks like a change.
    fn foto(&mut self) -> Result<String, String> { self.js("document.activeElement&&document.activeElement.blur&&document.activeElement.blur(),0"); self.chiedi("Input.dispatchMouseEvent", json!({"type": "mouseMoved", "x": 2, "y": 2}), 5.0).ok(); Ok(self.chiedi("Page.captureScreenshot", json!({"format": "png"}), 15.0)?["data"].as_str().unwrap_or("").into()) }
    fn misura(&mut self, l: u32, a: u32) { self.chiedi("Emulation.setDeviceMetricsOverride", json!({"width": l, "height": a, "deviceScaleFactor": 1, "mobile": false}), 5.0).ok(); }
    fn tasto(&mut self, k: &str, codice: u32) { for t in ["rawKeyDown", "keyUp"] { self.chiedi("Input.dispatchKeyEvent", json!({"type": t, "key": k, "code": if k == " " { "Space" } else { k }, "windowsVirtualKeyCode": codice}), 5.0).ok(); self.aspetta(0.12); } }
    fn clic(&mut self, x: f64, y: f64) { for t in ["mousePressed", "mouseReleased"] { self.chiedi("Input.dispatchMouseEvent", json!({"type": t, "x": x, "y": y, "button": "left", "clickCount": 1}), 5.0).ok(); } }

    fn errori(&mut self) -> Vec<String> {
        let mut o: Vec<String> = vec![];
        for v in std::mem::take(&mut self.eventi) { if v["method"] == "Runtime.exceptionThrown" {
            let d = &v["params"]["exceptionDetails"]; let t = d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or("error").replace("file:///w/", "");
            let r = format!("{} (line {})", t.lines().take(3).collect::<Vec<_>>().join(" "), d["lineNumber"].as_u64().unwrap_or(0) + 1);
            if !o.contains(&r) { o.push(r); }
        } else if v["method"] == "Network.requestWillBeSent" { let u = v["params"]["request"]["url"].as_str().unwrap_or(""); if u.starts_with("http") { o.push(format!("\u{1}{u}")); } } }
        o
    }

    fn guarda(&mut self, f: &str, richiesta: &str, e: &mut Esito) {
        if let Err(x) = self.guarda_(f, richiesta, e) { if x.contains("non risponde") || x.contains("does not answer") || x.contains("capture screenshot") {
            // slow or really stuck? drawing here has no graphics card: a heavy page is not broken
            if self.chiedi("Runtime.evaluate", json!({"expression": "1", "returnByValue": true}), 12.0).is_ok() { e.ignoto.push(tr!("{f} (troppo pesante da provare senza scheda video)", "{f} (too heavy to check without a graphics card)",)); }
            else { e.problemi.push(format!("{f}: the page freezes the browser (endless loop or far too much work per frame)")); } } else { e.ignoto.push(format!("{f} ({x})")); } }
    }
    fn guarda_(&mut self, f: &str, richiesta: &str, e: &mut Esito) -> Result<(), String> {
        self.sess.clear(); self.eventi.clear();
        let t = self.chiedi("Target.createTarget", json!({"url": "about:blank"}), 30.0)?["targetId"].clone();
        self.sess = self.chiedi("Target.attachToTarget", json!({"targetId": t, "flatten": true}), 30.0)?["sessionId"].as_str().unwrap_or("").into();
        for m in ["Page.enable", "Runtime.enable", "Network.enable"] { self.chiedi(m, json!({}), 5.0)?; }
        self.misura(1280, 720);
        let url = f.split('/').map(|p| p.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>()).collect::<Vec<_>>().join("/");
        self.chiedi("Page.navigate", json!({"url": format!("file:///w/{url}")}), 9.0)?;
        self.aspetta(1.8);
        let mut foto = self.foto()?;
        let (rete, mut err): (Vec<_>, Vec<_>) = self.errori().into_iter().partition(|x| x.starts_with('\u{1}'));
        let svg = est(f) == "svg";
        let vuota = foto.len() < 9000 && self.js("(document.body?document.body.innerText.trim().length:0)+document.querySelectorAll('img,video,input,button').length") == 0;
        if let Some(d) = salva(&foto) { e.foto = Some(d); }
        // with pieces taken from the network it cannot be judged here: the check is offline
        if !rete.is_empty() {
            e.difetti.push(tr!("{f} prende risorse dalla rete ({})", "{f} loads things from the network ({})", rete[0][1..].chars().take(70).collect::<String>()));
            if !err.is_empty() || vuota { e.ignoto.push(tr!("{f} (senza rete non parte)", "{f} (needs the network)",)); return Ok(()); }
        }
        if vuota && err.is_empty() { err.push(if svg { "the image is blank or not valid SVG".into() } else { "the page opens but shows nothing at all".into() }); }
        if !err.is_empty() { e.problemi.push(format!("{f}: when opened in a browser: {}", err.iter().take(4).cloned().collect::<Vec<_>>().join("; "))); return Ok(()); }
        let r = richiesta.to_lowercase();
        let gioco = ["gioco", "giochi", "game", "giocabil", "playable"].iter().any(|x| r.contains(x)); let anima = ["anima", "fisica", "simula", "physics", "3d", "video"].iter().any(|x| r.contains(x));
        if !svg && (gioco || anima) {
            let prima = foto.clone(); let mut viste = BTreeSet::new();
            if gioco {
                let b = self.js(&format!("(()=>{{const b=[...document.querySelectorAll('button,[role=button],a')].find(x=>x.offsetParent&&/{VIA}/i.test(x.innerText));if(!b)return null;const r=b.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]}})()"));
                match (b[0].as_f64(), b[1].as_f64()) { (Some(x), Some(y)) => self.clic(x, y), _ => self.clic(640.0, 360.0) }
                self.aspetta(0.5);
                for i in 0..4 { self.tasto(" ", 32); if i % 2 == 0 { self.tasto("ArrowRight", 39) } else { self.tasto("ArrowLeft", 37) } if i == 1 { self.tasto("Enter", 13); } foto = self.foto()?; viste.insert(foto.clone()); }
            } else { for _ in 0..3 { self.aspetta(0.5); viste.insert(self.foto()?); } self.clic(640.0, 360.0); self.aspetta(0.5); viste.insert(self.foto()?); }
            let fermo = viste.len() == 1 && viste.contains(&prima);
            if fermo { let m = if gioco { "the game does not start or react: the screen never changes after clicking and pressing Space, Enter and arrows" } else { "nothing moves: the screen is identical over two seconds and after a click" }; if gioco { e.problemi.push(format!("{f}: {m}")); return Ok(()); } e.difetti.push(tr!("{f}: non si muove niente", "{f}: nothing moves",)); }
            if let Some(d) = salva(&foto) { e.foto = Some(d); }
        }
        let uso: Vec<String> = self.errori().into_iter().filter(|x| !x.starts_with('\u{1}')).collect();
        if !uso.is_empty() { e.problemi.push(format!("{f}: errors while using the page: {}", uso.iter().take(4).cloned().collect::<Vec<_>>().join("; "))); return Ok(()); }
        if !svg && !gioco && !anima {
            self.misura(390, 800); self.aspetta(0.4);
            if self.js("document.documentElement.scrollWidth > innerWidth + 2") == true { e.difetti.push(tr!("{f}: su telefono esce dallo schermo", "{f}: overflows the screen on a phone",)); }
        }
        e.fatto.push(tr!("{f} si apre{}", "{f} opens{}", if gioco { tr!(" e risponde ai comandi", " and answers the controls") } else { tr!(" senza errori", " without errors") }));
        self.sess.clear(); self.chiedi("Target.closeTarget", json!({"targetId": t}), 5.0).ok();
        Ok(())
    }
}

fn salva(b64: &str) -> Option<PathBuf> {
    let (mut o, mut a, mut n) = (Vec::with_capacity(b64.len() * 3 / 4), 0u32, 0);
    for c in b64.bytes() { let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => continue }; a = a << 6 | v as u32; n += 6; if n >= 8 { n -= 8; o.push((a >> n) as u8); a &= (1 << n) - 1; } }
    let p = crate::sessioni::dati().join("ultima-foto.png"); std::fs::write(&p, o).ok()?; Some(p)
}

#[cfg(test)]
mod t {
    use super::*;
    fn b(n: &str, f: &[(&str, &str)]) -> Box_ { let r = std::env::temp_dir().join(format!("tizzone-vf-{n}-{}", std::process::id())); std::fs::remove_dir_all(&r).ok(); for (k, t) in f { let p = r.join(k); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, t).unwrap(); } Box_ { root: r, net: false, timeout: 20, max_out: 4000, ferma: Default::default(), sola_lettura: false, tmp: None } }
    fn v(n: &str, f: &[(&str, &str)], q: &str) -> Esito { let x = b(n, f); let e = prova(&x, &f.iter().map(|y| y.0.to_string()).collect::<Vec<_>>(), q); std::fs::remove_dir_all(&x.root).ok(); e }
    #[test] fn codice() {
        assert!(!v("py", &[("a.py", "x = 1\n")], "").rotto()); assert!(v("py2", &[("a.py", "def x(:\n")], "").rotto());
        assert!(v("js", &[("a.js", "let x = ;")], "").rotto()); assert!(v("json", &[("a.json", "{a}")], "").rotto());
        assert!(v("t", &[("a.py", "def f(): return 1\n"), ("test_a.py", "from a import f\ndef test_f(): assert f() == 2\n")], "").rotto());
        assert!(v("mio", &[("a.xyz", "x"), ("TIZZONE.md", "controllo: exit 3")], "").rotto()); assert!(!v("boh", &[("a.xyz", "x")], "").ignoto.is_empty());
    }
    #[test] fn sculta() { if crate::tools::programma("sculta").is_none() { return; } assert!(!v("sc", &[("a.sculta", "a = box(1,1,1) | mat(\"x\", color=(1,0,0))\n")], "").rotto()); let e = v("sc2", &[("a.sculta", "a = cubo(1)\n")], ""); assert!(e.problemi[0].contains("cubo"), "{e:?}"); }
    #[test] fn svista_di_alfabeto() { let e = v("alf", &[("a.md", "Il mare \u{8ff0}\u{8ff0} calmo\n")], "scrivi un testo"); assert!(!e.rotto() && e.ritocchi[0].contains("line 1"), "{e:?}"); assert!(v("alf2", &[("a.md", "\u{8ff0}")], "scrivi in cinese").ritocchi.is_empty()); }
    // one test per page, so that they run together
    #[test] fn pagine_sana() { if chrome().is_none() { return; } let ok = v("ok", &[("index.html", "<h1>Ciao a tutti</h1><p>testo della pagina</p>")], "fammi un sito"); assert!(!ok.rotto() && ok.fatto.len() == 1, "{ok:?}"); }
    #[test] fn pagine_errore() { if chrome().is_none() { return; } let e = v("err", &[("un nome.html", "<h1>x</h1><script>manca()</script>")], ""); assert!(e.problemi.first().is_some_and(|p| p.contains("manca is not defined")), "{e:?}"); }
    #[test] fn pagine_vuota() { if chrome().is_none() { return; } let e = v("vuota", &[("a.html", "<canvas></canvas>")], ""); assert!(e.rotto(), "{e:?}"); }
    #[test] fn pagine_ferma() { if chrome().is_none() { return; } let e = v("fermo", &[("a.html", "<h1>Gioco</h1><button>Gioca</button>")], "fammi un gioco"); assert!(e.rotto(), "{e:?}"); }
    #[test] fn pagine_gioco() { if chrome().is_none() { return; } let g = v("gioco", &[("a.html", "<h1 id=h>Gioco</h1><button onclick=\"n=1\">Gioca</button><script>let n=0;onkeydown=()=>{if(n)h.textContent='punti '+(++n)}</script>")], "un gioco"); assert!(!g.rotto(), "{g:?}"); }
    #[test] fn pagine_bloccata() { if chrome().is_none() { return; } let e = v("blocco", &[("a.html", "<h1>x</h1><script>while(true){}</script>")], ""); assert!(e.rotto(), "{e:?}"); }
}
