//! Minimal client for local servers: HTTP/1.1 over TcpStream, SSE answers, times measured here.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct Server { pub addr: String, pub model: String, pub extra: Value, pub timeout: u64, pub ferma: Ferma }

/// Shared switch: `tira` closes the open connection, so even a pending read is released at once.
#[derive(Clone, Default)]
pub struct Ferma(Arc<AtomicBool>, Arc<Mutex<Option<TcpStream>>>);
impl Ferma {
    pub fn tirata(&self) -> bool { self.0.load(Ordering::Relaxed) }
    pub fn tira(&self) { self.0.store(true, Ordering::Relaxed); if let Some(s) = self.1.lock().unwrap().take() { s.shutdown(std::net::Shutdown::Both).ok(); } }
}

/// A piece of the answer as it arrives. `Argomenti` carries the tool name and the raw text of its arguments.
pub enum Pezzo<'a> { Testo(&'a str), Pensiero(&'a str), Argomenti(&'a str, &'a str) }

#[derive(Default, Clone, Debug)]
pub struct Reply {
    pub text: String, pub think: String, pub calls: Vec<Call>, pub finish: String,
    pub ptok: u64, pub cached: u64, pub ctok: u64, pub rtok: u64,
    pub ttft: f64, pub total: f64, pub gen_tps: f64, pub read_tps: f64,
    /// Seconds spent writing the reasoning and the rest (answer and tools).
    pub sec_pensa: f64, pub sec_scrive: f64, pub timings: Value,
}
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Call { pub id: String, pub name: String, pub args: String }

enum Body<R: BufRead> { Chunked(R, usize), Plain(R) }
impl<R: BufRead> Read for Body<R> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Body::Plain(r) => r.read(out),
            Body::Chunked(r, left) => {
                if *left == 0 {
                    let mut l = String::new();
                    loop { l.clear(); if r.read_line(&mut l)? == 0 { return Ok(0); } if !l.trim().is_empty() { break; } }
                    let h = l.trim().split(';').next().unwrap_or("0");
                    *left = usize::from_str_radix(h, 16).map_err(|_| std::io::Error::other(tr!("chunk non valido: {h}", "invalid chunk: {h}",)))?;
                    if *left == 0 { return Ok(0); }
                }
                let n = out.len().min(*left);
                let k = r.read(&mut out[..n])?;
                *left -= k;
                Ok(k)
            }
        }
    }
}

fn open(addr: &str, method: &str, path: &str, body: &str, timeout: u64, ferma: Option<&Ferma>) -> Result<(u16, BufReader<Box<dyn Read>>), String> {
    let e = |x: std::io::Error| format!("{addr}: {x}");
    let mut s = TcpStream::connect(addr).map_err(e)?;
    s.set_nodelay(true).ok();
    if let Some(f) = ferma { *f.1.lock().unwrap() = s.try_clone().ok(); if f.tirata() { return Err("interrotto".into()); } }
    s.set_read_timeout(Some(Duration::from_secs(timeout))).ok();
    write!(s, "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nAccept: text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", body.len()).map_err(e)?;
    s.write_all(body.as_bytes()).map_err(e)?;
    let mut r = BufReader::new(s);
    let mut l = String::new();
    r.read_line(&mut l).map_err(e)?;
    let code = l.split_whitespace().nth(1).and_then(|x| x.parse().ok()).ok_or(tr!("risposta HTTP non valida: {l}", "invalid HTTP response: {l}",))?;
    let mut chunked = false;
    loop {
        l.clear();
        if r.read_line(&mut l).map_err(e)? == 0 || l.trim().is_empty() { break; }
        let low = l.to_ascii_lowercase();
        if low.starts_with("transfer-encoding:") && low.contains("chunked") { chunked = true; }
    }
    let b: Box<dyn Read> = if chunked { Box::new(Body::Chunked(r, 0)) } else { Box::new(Body::Plain(r)) };
    Ok((code, BufReader::new(b)))
}

pub fn get(addr: &str, path: &str) -> Result<Value, String> {
    let (c, mut r) = open(addr, "GET", path, "", 10, None)?;
    let mut s = String::new();
    r.read_to_string(&mut s).map_err(|e| e.to_string())?;
    if c != 200 { return Err(format!("HTTP {c}")); }
    serde_json::from_str(&s).map_err(|e| e.to_string())
}

fn merge(a: &mut Value, b: &Value) {
    if let (Some(a), Some(b)) = (a.as_object_mut(), b.as_object()) { for (k, v) in b { a.insert(k.clone(), v.clone()); } }
}

impl Server {
    /// A streaming request. `opts` wins over `extra`. `on` gets the pieces as they arrive. If `ferma` is pulled it returns what there is, with `finish` = "interrotto".
    pub fn chat(&self, msgs: &[Value], tools: Option<&Value>, opts: &Value, on: &mut dyn FnMut(Pezzo)) -> Result<Reply, String> {
        let mut b = json!({"model": self.model, "messages": msgs, "stream": true, "stream_options": {"include_usage": true}});
        if let Some(t) = tools { b["tools"] = t.clone(); }
        merge(&mut b, &self.extra);
        merge(&mut b, opts);
        let body = b.to_string();
        let t0 = Instant::now();
        let (code, mut r) = match open(&self.addr, "POST", "/v1/chat/completions", &body, self.timeout, Some(&self.ferma)) {
            Err(_) if self.ferma.tirata() => return Ok(Reply { finish: "interrotto".into(), ..Default::default() }),
            x => x?,
        };
        if code != 200 {
            let mut s = String::new();
            r.read_to_string(&mut s).ok();
            return Err(format!("HTTP {code}: {}", s.chars().take(400).collect::<String>()));
        }
        let mut o = Reply::default();
        let (mut first, mut last, mut finito) = (None, None, None); // over when the first word outside the reasoning arrives
        let (mut line, mut nt, mut na, mut visti) = (String::new(), 0u64, 0u64, 0u64);
        loop {
            line.clear();
            match r.read_line(&mut line) {
                _ if self.ferma.tirata() => { o.finish = "interrotto".into(); break; }
                Ok(0) => break,
                Err(e) => return Err(tr!("flusso interrotto: {e}", "stream interrupted: {e}",)),
                _ => {}
            }
            let Some(d) = line.trim().strip_prefix("data:") else { continue };
            let d = d.trim();
            if d == "[DONE]" { break; }
            let Ok(v) = serde_json::from_str::<Value>(d) else { continue };
            if let Some(e) = v.get("error") { return Err(tr!("errore dal server: {e}", "server error: {e}",)); }
            if let Some(u) = v.get("usage").filter(|u| u.is_object()) {
                o.ptok = u["prompt_tokens"].as_u64().unwrap_or(o.ptok);
                o.ctok = u["completion_tokens"].as_u64().unwrap_or(o.ctok);
                o.cached = u["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or(o.cached);
                o.rtok = u["completion_tokens_details"]["reasoning_tokens"].as_u64().unwrap_or(o.rtok);
            }
            if let Some(t) = v.get("timings").filter(|t| t.is_object()) { o.timings = t.clone(); }
            let c = &v["choices"][0];
            if let Some(f) = c["finish_reason"].as_str() { o.finish = f.into(); }
            let dl = &c["delta"];
            let mut any = false;
            if let Some(s) = dl["reasoning_content"].as_str().or(dl["reasoning"].as_str()).filter(|s| !s.is_empty()) { o.think.push_str(s); nt += s.chars().count() as u64; on(Pezzo::Pensiero(s)); any = true; }
            if let Some(s) = dl["content"].as_str().filter(|s| !s.is_empty()) { o.text.push_str(s); na += s.chars().count() as u64; on(Pezzo::Testo(s)); any = true; }
            for t in dl["tool_calls"].as_array().into_iter().flatten() {
                let i = t["index"].as_u64().unwrap_or(0) as usize;
                if i > 63 { continue; }
                while o.calls.len() <= i { o.calls.push(Call::default()); }
                if let Some(s) = t["id"].as_str() { o.calls[i].id = s.into(); }
                if let Some(s) = t["function"]["name"].as_str() { o.calls[i].name.push_str(s); }
                match &t["function"]["arguments"] { Value::String(s) => { o.calls[i].args.push_str(s); na += s.chars().count() as u64; on(Pezzo::Argomenti(&o.calls[i].name, s)); } Value::Null => {} x => o.calls[i].args = x.to_string() }
                any = true;
            }
            if any { let n = Instant::now(); first.get_or_insert(n); last = Some(n); if na > 0 { finito.get_or_insert(n); } }
            if any && nt + na > visti + 400 { visti = nt + na; if si_ripete(&o.think) || si_ripete(&o.text) { o.finish = "ripetizione".into(); break; } }
        }
        o.total = t0.elapsed().as_secs_f64();
        o.ttft = first.map(|f| (f - t0).as_secs_f64()).unwrap_or(o.total);
        if o.rtok == 0 && nt > 0 { o.rtok = o.ctok * nt / (nt + na).max(1); } // estimated from the characters if the server does not say
        if let (Some(f), Some(l)) = (first, last) { let s = (l - f).as_secs_f64(); if s > 0.0 && o.ctok > 1 { o.gen_tps = (o.ctok - 1) as f64 / s; }
            let m = finito.unwrap_or(l); o.sec_pensa = (m - f).as_secs_f64(); o.sec_scrive = (l - m).as_secs_f64(); }
        if o.ttft > 0.0 { o.read_tps = o.ptok.saturating_sub(o.cached) as f64 / o.ttft; }
        self.ferma.1.lock().unwrap().take();
        if o.finish == "interrotto" || o.finish == "ripetizione" { o.calls.clear(); return Ok(o); } // half-written calls: better none
        o.calls.retain(|c| !c.name.is_empty());
        if o.calls.is_empty() && tools.is_some() { o.calls = recover_calls(&o.text); }
        Ok(o)
    }
}

/// The last 160 letters appear at least 6 times in the last 6000: the model is going in circles.
pub fn si_ripete(t: &str) -> bool {
    let da = |n: usize| t.char_indices().rev().nth(n - 1).map(|x| x.0);
    let (Some(a), b) = (da(160), da(6000).unwrap_or(0)) else { return false };
    let coda = &t[a..];
    coda.chars().filter(|c| c.is_alphanumeric()).count() > 40 && t[b..].matches(coda).count() >= 6
}

/// Recovers calls written as text: <tool_call>{...}</tool_call>, [TOOL_CALLS]name{...}, Qwen's XML form.
pub fn recover_calls(t: &str) -> Vec<Call> {
    let mut v = vec![];
    let mk = |name: &str, args: String, n: usize| Call { id: format!("rec{n}"), name: name.into(), args };
    for p in t.split("<tool_call>").skip(1) {
        let p = p.split("</tool_call>").next().unwrap_or(p).trim();
        if let Ok(j) = serde_json::from_str::<Value>(&fix_json(p)) {
            if let Some(n) = j["name"].as_str() { let a = j.get("arguments").or(j.get("parameters")).cloned().unwrap_or(json!({})); v.push(mk(n, a.as_str().map(String::from).unwrap_or_else(|| a.to_string()), v.len())); }
        } else if let Some(f) = p.split("<function=").nth(1) {
            let name = f.split('>').next().unwrap_or("").trim();
            let mut a = json!({});
            for q in f.split("<parameter=").skip(1) {
                if let Some((k, r)) = q.split_once('>') { let val = r.split("</parameter>").next().unwrap_or(r); a[k.trim()] = json!(val.strip_prefix('\n').unwrap_or(val).strip_suffix('\n').unwrap_or(val.strip_prefix('\n').unwrap_or(val))); }
            }
            v.push(mk(name, a.to_string(), v.len()));
        }
    }
    if v.is_empty() {
        for p in t.split("[TOOL_CALLS]").skip(1) {
            if let Some(i) = p.find('{') { let n = p[..i].replace("[ARGS]", ""); if !n.trim().is_empty() { v.push(mk(n.trim(), fix_json(&p[i..]), v.len())); } }
        }
    }
    v
}

/// Repairs almost-valid JSON: text around it, newlines inside strings, trailing commas, unclosed brackets.
pub fn fix_json(s: &str) -> String {
    let s = &s[s.find(['{', '[']).unwrap_or(0)..];
    let (mut o, mut st, mut q, mut esc) = (String::with_capacity(s.len() + 8), vec![], false, false);
    for c in s.chars() {
        if q {
            match c { _ if esc => { esc = false; o.push(c) } '\\' => { esc = true; o.push(c) } '"' => { q = false; o.push(c) } '\n' => o.push_str("\\n"), '\r' => o.push_str("\\r"), '\t' => o.push_str("\\t"), _ => o.push(c) }
            continue;
        }
        match c {
            '"' => { q = true; o.push(c) }
            '{' => { st.push('}'); o.push(c) }
            '[' => { st.push(']'); o.push(c) }
            '}' | ']' => {
                while o.ends_with(|x: char| x == ',' || x.is_whitespace()) { o.pop(); }
                while let Some(x) = st.pop() { o.push(x); if x == c { break; } }
                if st.is_empty() { return o; }
            }
            _ => o.push(c),
        }
    }
    if q { if esc { o.pop(); } o.push('"'); }
    while o.ends_with(|x: char| x == ',' || x.is_whitespace()) { o.pop(); }
    while let Some(x) = st.pop() { o.push(x); }
    o
}

#[cfg(test)]
mod t {
    use super::*;
    #[test] fn ripara_json() {
        for (a, b) in [("{\"a\":1,}", "{\"a\":1}"), ("testo {\"a\":[1,2", "{\"a\":[1,2]}"), ("{\"a\":\"x\ny\"} coda", "{\"a\":\"x\\ny\"}"), ("{\"a\":\"}\"}", "{\"a\":\"}\"}")] { assert_eq!(fix_json(a), b); serde_json::from_str::<Value>(b).unwrap(); }
    }
    #[test] fn recupera_chiamate() {
        let c = recover_calls("ok <tool_call>{\"name\":\"read\",\"arguments\":{\"path\":\"a\"}}</tool_call>"); assert_eq!((c[0].name.as_str(), c[0].args.as_str()), ("read", "{\"path\":\"a\"}"));
        let c = recover_calls("<tool_call>\n<function=run>\n<parameter=cmd>\nls -l\n</parameter>\n</function>\n</tool_call>"); assert_eq!((c[0].name.as_str(), c[0].args.as_str()), ("run", "{\"cmd\":\"ls -l\"}"));
        assert_eq!(recover_calls("[TOOL_CALLS]run[ARGS]{\"cmd\":\"ls\"}")[0].name, "run");
        assert!(recover_calls("niente").is_empty());
    }
    #[test] fn vede_le_ripetizioni() {
        let giro = "aspetta, forse devo ricontrollare il file prima di scrivere la risposta finale, quindi lo rileggo ancora una volta con calma. ";
        assert!(si_ripete(&giro.repeat(12))); assert!(!si_ripete(&giro.repeat(3))); assert!(!si_ripete(&(0..900).map(|i| format!("riga numero {i} del file\n")).collect::<String>())); assert!(!si_ripete(&"-".repeat(3000)));
    }
    #[test] fn legge_chunked() {
        let mut s = String::new(); Body::Chunked(BufReader::new(&b"5\r\nhello\r\n3;x=1\r\n ok\r\n0\r\n\r\n"[..]), 0).read_to_string(&mut s).unwrap(); assert_eq!(s, "hello ok");
    }
}
