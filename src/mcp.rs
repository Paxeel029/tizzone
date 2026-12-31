//! MCP without overloading the model: every server goes through ONE tool, and only the useful functions of each are shown.
use crate::api::{Call, Ferma};
use crate::tools::clip;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

pub struct Voce { pub nome: String, pub cosa: String, pub acceso: bool, pub pronto: bool }
struct Vivo { k: Child, su: ChildStdin, giu: Receiver<Value>, id: u64, funzioni: Vec<Value>, sito: Option<(Child, u16)>, prefisso: String }
impl Drop for Vivo { fn drop(&mut self) { Command::new("kill").args(["-TERM", "--", &format!("-{}", self.k.id())]).stderr(Stdio::null()).status().ok(); self.k.kill().ok(); self.k.wait().ok(); if let Some((s, _)) = &mut self.sito { drop(s.stdin.take()); s.wait().ok(); } } }

/// The known servers, the ones the user wants in this conversation and the ones already running.
#[derive(Default)]
pub struct Parco { conf: BTreeMap<String, Value>, accesi: Vec<String>, vivi: BTreeMap<String, Vivo> }

/// Fixed versions: what runs on the computer does not change by itself.
fn predefiniti() -> Value {
    json!({
        "browser": {"cosa": tr!("usa un browser vero: apre, clicca, scrive", "uses a real browser: opens, clicks, types"), "command": "agent-browser", "args": ["mcp", "--tools", "core,debug"], "prefisso": "agent_browser_", "solo": ["agent_browser_open", "agent_browser_snapshot", "agent_browser_click", "agent_browser_fill", "agent_browser_press", "agent_browser_select", "agent_browser_get_text", "agent_browser_wait_for_text", "agent_browser_errors", "agent_browser_screenshot"], "browser": true},
        "sculta": {"cosa": tr!("modelli 3D a passi (di solito basta il comando)", "3D models step by step (the command is usually enough)"), "command": "sculta-mcp", "args": ["--root", "."]},
        "shadcn": {"cosa": tr!("cerca componenti shadcn ed esempi", "finds shadcn components and examples"), "command": "npx", "args": ["-y", "shadcn@4.24.1", "mcp"], "serve": "components.json", "solo": ["search_items_in_registries", "view_items_in_registries", "get_item_examples_from_registries", "get_add_command_for_items"]}
    })
}
pub fn file() -> PathBuf { PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config/tizzone/mcp.json") }

impl Parco {
    /// The built-in ones plus those in mcp.json (same format as Claude Code: command, args, env).
    pub fn leggi() -> Parco {
        let mut c: BTreeMap<String, Value> = predefiniti().as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        if let Some(m) = std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) { for (k, v) in m.get("mcpServers").unwrap_or(&m).as_object().into_iter().flatten() { if v.is_null() { c.remove(k); } else if v["command"].is_string() { c.insert(k.clone(), v.clone()); } } }
        Parco { conf: c, ..Default::default() }
    }
    pub fn elenco(&self) -> Vec<Voce> { self.conf.iter().map(|(k, v)| Voce { nome: k.clone(), cosa: v["cosa"].as_str().unwrap_or(tr!("aggiunto da te", "added by you")).into(), acceso: self.accesi.contains(k), pronto: self.vivi.contains_key(k) }).collect() }
    pub fn gira(&mut self, n: &str) -> bool { if let Some(i) = self.accesi.iter().position(|x| x == n) { self.accesi.remove(i); self.vivi.remove(n); false } else { self.accendi(n) } }
    pub fn accendi(&mut self, n: &str) -> bool { if self.conf.contains_key(n) && !self.accesi.iter().any(|x| x == n) { self.accesi.push(n.into()); true } else { false } }

    /// A skill would like it: it turns on by itself only if it makes sense (for shadcn, a project that uses it).
    pub fn suggerito(&mut self, n: &str, dir: &std::path::Path) -> bool {
        let Some(c) = self.conf.get(n) else { return false };
        if c["serve"].as_str().is_some_and(|f| !dir.join(f).exists()) { return false; }
        self.accendi(n)
    }

    /// Starts the enabled ones; returns warnings for those that fail (and disables them: the model must not try).
    pub fn prepara(&mut self, f: &Ferma, dir: &std::path::Path) -> Vec<String> {
        let mut o = vec![];
        for n in self.accesi.clone() { if !self.vivi.contains_key(&n) { match Vivo::apri(&self.conf[&n], f, dir) { Ok(v) => { self.vivi.insert(n, v); } Err(e) => { self.accesi.retain(|x| *x != n); o.push(tr!("{n} non parte: {e}", "{n} does not start: {e}",)); } } } }
        o
    }
    /// The only extra tool, with the short list of what can be called. None if nothing is on.
    pub fn schema(&self) -> Option<Value> {
        if self.vivi.is_empty() { return None; }
        let mut d = String::from("Call a connected program. Functions by server (? = optional):");
        for (n, v) in &self.vivi { d.push_str(&format!("\n[{n}]")); if let Some((_, p)) = &v.sito { d.push_str(&format!(" the work folder /w is served at http://127.0.0.1:{p}/ : open pages there")); } for t in &v.funzioni {
            let p = &t["inputSchema"]["properties"]; let ob: Vec<&str> = t["inputSchema"]["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let a: Vec<String> = p.as_object().into_iter().flatten().filter(|(k, _)| v.prefisso.is_empty() || matches!(k.as_str(), "url" | "selector" | "text" | "key" | "values" | "interactive" | "path")).map(|(k, x)| format!("{k}{}:{}", if ob.contains(&k.as_str()) { "" } else { "?" }, x["type"].as_str().unwrap_or("any"))).take(8).collect();
            d.push_str(&format!("\n- {}({}) {}", t["name"].as_str().map(|n| n.strip_prefix(v.prefisso.as_str()).unwrap_or(n)).unwrap_or(""), a.join(", "), t["description"].as_str().unwrap_or("").trim().split(['.', '\n']).next().unwrap_or("").chars().take(110).collect::<String>()));
        } }
        Some(json!({"type": "function", "function": {"name": "mcp", "description": d, "parameters": {"type": "object", "properties": {"server": {"type": "string"}, "tool": {"type": "string"}, "args": {"type": "object"}}, "required": ["server", "tool", "args"]}}}))
    }
    /// Is this call for us? Small models sometimes use the function name directly.
    pub fn mio(&self, c: &Call) -> bool { c.name == "mcp" || self.dove(&c.name).is_some() }
    fn dove(&self, t: &str) -> Option<String> { self.vivi.iter().find(|(_, v)| v.funzioni.iter().any(|f| f["name"].as_str().is_some_and(|n| n == t || n.strip_prefix(v.prefisso.as_str()) == Some(t)))).map(|(n, _)| n.clone()) }
    pub fn chiama(&mut self, c: &Call, f: &Ferma, max: usize) -> String {
        let a: Value = serde_json::from_str(&c.args).or_else(|_| serde_json::from_str(&crate::api::fix_json(&c.args))).unwrap_or(json!({}));
        let (t, args) = if c.name == "mcp" { (a["tool"].as_str().unwrap_or("").to_string(), match &a["args"] { Value::String(s) => serde_json::from_str(&crate::api::fix_json(s)).unwrap_or(json!({})), Value::Null => json!({}), x => x.clone() }) } else { (c.name.clone(), a.clone()) };
        let Some(n) = self.dove(&t) else { return format!("error: no connected function named {t:?}. Use one from the mcp tool description") };
        let v = self.vivi.get_mut(&n).unwrap(); let t = if t.starts_with(&v.prefisso) { t } else { format!("{}{t}", v.prefisso) };
        // the model knows the folder as /w: for the browser it is a site
        let args = match (&v.sito, args["url"].as_str()) { (Some((_, p)), Some(u)) => { let mut x = args.clone(); if let Some(r) = u.strip_prefix("file://").unwrap_or(u).strip_prefix("/w/") { x["url"] = json!(format!("http://127.0.0.1:{p}/{r}")); } x } _ => args };
        match v.chiedi("tools/call", json!({"name": t, "arguments": args}), if v.sito.is_some() { 45 } else { 180 }, f) {
            Err(e) => { if e.contains("chiuso") || e.contains("closed") { self.vivi.remove(&n); } format!("error: {n}: {e}") }
            Ok(r) => {
                let mut o = vec![];
                for x in r["content"].as_array().into_iter().flatten() { match x["type"].as_str().unwrap_or("") { "text" => o.push(x["text"].as_str().unwrap_or("").to_string()), "image" => o.push("[an image was produced: you cannot see it, check with text functions]".into()), k => o.push(format!("[{k}]")) } }
                if o.is_empty() && !r["structuredContent"].is_null() { o.push(r["structuredContent"].to_string()); }
                let s = o.join("\n"); clip(&if r["isError"] == true { format!("error: {s}") } else if s.trim().is_empty() { "done".into() } else { s }, max)
            }
        }
    }
}

/// The working folder as a site, for this computer only: the browser sees that and not all the user's files.
fn sito(dir: &std::path::Path, exe: &std::path::Path, sessione: &dyn Fn(&mut Command)) -> Option<(Child, u16)> {
    use std::os::unix::process::CommandExt;
    let p = std::net::TcpListener::bind("127.0.0.1:0").ok()?.local_addr().ok()?.port();
    // when Tizzone ends, even abruptly, the pipe closes: the site stops and closes the browser
    const S: &str = "import sys,threading,subprocess,http.server as h,functools\nclass Q(h.SimpleHTTPRequestHandler):\n    def log_message(s,*a): pass\nv=h.ThreadingHTTPServer(('127.0.0.1',int(sys.argv[1])),functools.partial(Q,directory=sys.argv[2])); threading.Thread(target=v.serve_forever,daemon=True).start()\nsys.stdin.read()\nsubprocess.run([sys.argv[3],'close'],timeout=8,stdout=-3,stderr=-3)";
    let mut c = Command::new("python3"); sessione(&mut c); c.process_group(0);
    let k = c.args(["-c", S, &p.to_string()]).arg(dir).arg(exe).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?; Some((k, p))
}

impl Vivo {
    fn apri(c: &Value, f: &Ferma, dir: &std::path::Path) -> Result<Vivo, String> {
        use std::os::unix::process::CommandExt;
        let browser = c["browser"].as_bool().unwrap_or(false);
        let nome = c["command"].as_str().unwrap_or("");
        let exe = crate::tools::programma(nome).filter(|_| browser).unwrap_or_else(|| nome.into());
        // every Tizzone has its own browser, which closes with it and uses the Chromium already present
        let sessione = |p: &mut Command| { if browser { p.env("AGENT_BROWSER_IDLE_TIMEOUT_MS", "900000").env("AGENT_BROWSER_ARGS", "--use-angle=gl-egl,--ignore-gpu-blocklist").env("AGENT_BROWSER_SESSION", format!("tizzone-{}", std::process::id())).env("AGENT_BROWSER_SCREENSHOT_DIR", std::env::temp_dir().join("tizzone-browser")); if let Some(c) = crate::verifica::chrome() { p.env("AGENT_BROWSER_EXECUTABLE_PATH", c); } } };
        let mut p = Command::new(&exe); sessione(&mut p);
        p.args(c["args"].as_array().into_iter().flatten().filter_map(Value::as_str)).current_dir(dir).process_group(0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        for (k, v) in c["env"].as_object().into_iter().flatten() { p.env(k, v.as_str().unwrap_or("")); }
        let mut k = p.spawn().map_err(|e| format!("{}: {e}", c["command"].as_str().unwrap_or("")))?;
        let (su, r) = (k.stdin.take().unwrap(), k.stdout.take().unwrap()); let (tx, giu) = channel();
        std::thread::spawn(move || for l in BufReader::new(r).lines().map_while(Result::ok) { if let Ok(v) = serde_json::from_str(&l) { if tx.send(v).is_err() { break; } } });
        let mut v = Vivo { k, su, giu, id: 0, funzioni: vec![], sito: if browser { sito(dir, &exe, &sessione) } else { None }, prefisso: c["prefisso"].as_str().unwrap_or("").into() };
        // the first time npx and uvx may have to download the program
        v.chiedi("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "tizzone", "version": env!("CARGO_PKG_VERSION")}}), 120, f)?;
        v.manda(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        let mut cur = Value::Null;
        for _ in 0..10 { let r = v.chiedi("tools/list", if cur.is_null() { json!({}) } else { json!({"cursor": cur}) }, 30, f)?; v.funzioni.extend(r["tools"].as_array().into_iter().flatten().cloned()); cur = r["nextCursor"].clone(); if cur.is_null() { break; } }
        if let Some(s) = c["solo"].as_array() { v.funzioni.retain(|t| s.contains(&t["name"])); }
        v.funzioni.truncate(12);
        if v.funzioni.is_empty() { return Err(tr!("nessuna funzione utile", "no useful function").into()); }
        Ok(v)
    }
    fn manda(&mut self, v: &Value) -> Result<(), String> { writeln!(self.su, "{v}").and_then(|_| self.su.flush()).map_err(|_| tr!("programma chiuso", "program closed").into()) }
    fn chiedi(&mut self, m: &str, p: Value, secs: u64, f: &Ferma) -> Result<Value, String> {
        self.id += 1; let id = self.id; self.manda(&json!({"jsonrpc": "2.0", "id": id, "method": m, "params": p}))?;
        let t = Instant::now();
        loop {
            if f.tirata() { return Err(tr!("interrotto", "interrupted").into()); }
            match self.giu.recv_timeout(Duration::from_millis(150)) {
                Ok(v) if v["id"] == id && v["method"].is_null() => return if v["error"].is_object() { Err(clip(v["error"]["message"].as_str().unwrap_or("errore"), 600)) } else { Ok(v["result"].clone()) },
                // the server asks us something: only ping has an answer
                Ok(v) if v["method"].is_string() && !v["id"].is_null() => { let r = if v["method"] == "ping" { json!({"jsonrpc": "2.0", "id": v["id"], "result": {}}) } else { json!({"jsonrpc": "2.0", "id": v["id"], "error": {"code": -32601, "message": "not supported"}}) }; self.manda(&r)?; }
                Ok(_) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(tr!("programma chiuso", "program closed").into()),
                Err(_) => if t.elapsed() > Duration::from_secs(secs) { return Err(tr!("nessuna risposta in {secs} s", "no answer in {secs} s",)); }
            }
        }
    }
}

#[cfg(test)]
mod t {
    use super::*;
    #[test] fn giro_completo() {
        let d = std::env::temp_dir().join(format!("tizzone-mcp-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("s.py"), r#"
import sys,json
for l in sys.stdin:
    q=json.loads(l); m=q.get("method")
    if "id" not in q or not m: continue
    r={"tools":[{"name":"somma","description":"Somma due numeri. Altro testo","inputSchema":{"properties":{"a":{"type":"number"},"b":{"type":"number"}},"required":["a"]}},{"name":"altra","inputSchema":{}}]} if m=="tools/list" else {"content":[{"type":"text","text":str(q["params"]["arguments"]["a"]+q["params"]["arguments"].get("b",0))},{"type":"image","data":""}]} if m=="tools/call" else {}
    print(json.dumps({"jsonrpc":"2.0","id":99,"method":"ping"}),flush=True); print(json.dumps({"jsonrpc":"2.0","id":q["id"],"result":r}),flush=True)
"#).unwrap();
        let mut p = Parco { conf: [("conti".to_string(), json!({"command": "python3", "args": [d.join("s.py")], "solo": ["somma"]})), ("rotto".to_string(), json!({"command": "/non/esiste"}))].into(), ..Default::default() };
        let f = Ferma::default(); assert!(p.schema().is_none()); assert!(p.accendi("conti") && p.accendi("rotto") && !p.accendi("boh"));
        assert_eq!(p.prepara(&f, &d).len(), 1); let s = p.schema().unwrap().to_string(); assert!(s.contains("somma(a:number, b?:number) Somma due numeri") && !s.contains("altra"), "{s}");
        let c = |n: &str, a: Value| Call { id: "1".into(), name: n.into(), args: a.to_string() };
        assert!(p.chiama(&c("mcp", json!({"server": "conti", "tool": "somma", "args": {"a": 2, "b": 3}})), &f, 500).starts_with("5\n[an image"));
        assert!(p.mio(&c("somma", json!({}))) && !p.mio(&c("read", json!({})))); assert!(p.chiama(&c("somma", json!({"a": 4})), &f, 500).starts_with('4')); assert!(p.chiama(&c("mcp", json!({"tool": "x"})), &f, 500).starts_with("error"));
        assert!(!p.gira("conti")); assert!(p.schema().is_none()); std::fs::remove_dir_all(&d).ok();
    }
}
