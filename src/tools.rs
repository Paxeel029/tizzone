//! Five tools, all closed inside the working folder. Commands run in bwrap.
use crate::api::{fix_json, Call, Ferma};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Box_ { pub root: PathBuf, pub net: bool, pub timeout: u64, pub max_out: usize, pub ferma: Ferma, pub sola_lettura: bool,
    /// a /tmp that survives between commands; without it every command finds an empty one
    pub tmp: Option<PathBuf> }

pub fn schema() -> Value {
    let f = |n: &str, d: &str, p: Value, r: Value| json!({"type":"function","function":{"name":n,"description":d,"parameters":{"type":"object","properties":p,"required":r}}});
    let s = |d: &str| json!({"type":"string","description":d});
    let i = |d: &str| json!({"type":"integer","description":d});
    json!([
        f("read", "Read a file with line numbers, or list a directory.", json!({"path":s("relative path"),"from":i("first line"),"lines":i("how many lines")}), json!(["path"])),
        f("write", "Create or overwrite a whole file.", json!({"path":s("relative path"),"content":s("full content")}), json!(["path","content"])),
        f("edit", "Replace one unique piece of text in a file.", json!({"path":s("relative path"),"old":s("exact text to replace"),"new":s("new text")}), json!(["path","old","new"])),
        f("search", "Find text in files, returns file:line.", json!({"text":s("text or regex"),"path":s("where, default .")}), json!(["text"])),
        f("run", "Run a shell command in the work folder.", json!({"cmd":s("command")}), json!(["cmd"]))
    ])
}

pub fn clip(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max { return s.into(); }
    let h = max * 2 / 3;
    let a: String = s.chars().take(h).collect();
    let b: String = s.chars().skip(n - (max - h)).collect();
    format!("{a}\n... [{} characters cut] ...\n{b}", n - max)
}

/// The user's programs the agent may use inside the fence: only these, not the whole home folder.
pub const PROGRAMMI: &[&str] = &["sculta"];
pub fn programma(n: &str) -> Option<PathBuf> { let p = PathBuf::from(std::env::var_os("HOME")?).join(".local/bin").join(n).canonicalize().ok()?; p.is_file().then_some(p) }

/// A temporary folder that deletes itself.
pub struct Provvisoria(pub PathBuf);
impl Provvisoria { pub fn nuova() -> Option<Self> { static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0); let p = std::env::temp_dir().join(format!("tizzone-tmp-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed))); fs::create_dir(&p).ok()?; Some(Self(p)) } }
impl Drop for Provvisoria { fn drop(&mut self) { fs::remove_dir_all(&self.0).ok(); } }

fn rust() -> Option<(PathBuf, PathBuf)> {
    static R: std::sync::OnceLock<Option<(PathBuf, PathBuf)>> = std::sync::OnceLock::new();
    R.get_or_init(|| { let h = PathBuf::from(std::env::var_os("HOME")?); let t = fs::read_dir(h.join(".rustup/toolchains")).ok()?.flatten().map(|e| e.path()).filter(|p| p.join("bin/cargo").is_file()).min_by_key(|p| !p.display().to_string().contains("stable"))?; Some((t, h.join(".cargo/registry"))) }).clone()
}

impl Box_ {
    fn path(&self, p: &str) -> Result<PathBuf, String> {
        let p = p.trim().trim_start_matches("/w/").trim_start_matches("./");
        let p = if p.is_empty() || p == "/w" { "." } else { p };
        if Path::new(p).components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) { return Err("path must stay inside the work folder".into()); }
        let full = self.root.join(p);
        let mut a = full.clone(); // the first existing ancestor must be inside the folder even after following links
        while a.symlink_metadata().is_err() { if !a.pop() { break; } }
        let (real, root) = (a.canonicalize().map_err(|e| e.to_string())?, self.root.canonicalize().map_err(|e| e.to_string())?);
        if !real.starts_with(&root) { return Err("path must stay inside the work folder".into()); }
        Ok(full)
    }

    pub fn call(&self, c: &Call) -> String {
        let a: Value = match serde_json::from_str(&c.args).or_else(|_| serde_json::from_str(&fix_json(&c.args))) { Ok(Value::Object(o)) => Value::Object(o), _ => return "error: arguments are not valid JSON".into() };
        let g = |k: &str| a[k].as_str().map(String::from).ok_or(format!("missing argument: {k}"));
        let n = |k: &str| a[k].as_u64().or(a[k].as_str().and_then(|s| s.parse().ok())).map(|x| x as usize);
        let r = (|| -> Result<String, String> { match c.name.as_str() {
            "write" | "edit" if self.sola_lettura => Err("files are read-only here, copy to /tmp to experiment".into()),
            "read" => self.read(&g("path")?, n("from").unwrap_or(1).max(1), n("lines").unwrap_or(400)),
            "write" => { let p = self.path(&g("path")?)?; if let Some(d) = p.parent() { fs::create_dir_all(d).map_err(|e| e.to_string())?; } let t = g("content")?; fs::write(&p, &t).map_err(|e| e.to_string())?; Ok(format!("written, {} lines", t.lines().count())) }
            "edit" => self.edit(&g("path")?, &g("old")?, &g("new")?),
            "search" => { let p = a["path"].as_str().unwrap_or("."); self.path(p)?; let (_, o) = self.sh(&["grep", "-rnIE", "--exclude-dir=.git", "-m", "20", "-e", &g("text")?, "--", p.trim_start_matches("/w/")], self.timeout); Ok(if o.trim().is_empty() { "no matches".into() } else { o }) }
            "run" => { let (code, o) = self.sh(&["bash", "-c", &g("cmd")?], self.timeout); Ok(format!("exit {code}\n{o}")) }
            x => Err(format!("unknown tool: {x}. Use read, write, edit, search, run")),
        } })();
        clip(&r.unwrap_or_else(|e| format!("error: {e}")), self.max_out)
    }

    fn read(&self, p: &str, from: usize, lines: usize) -> Result<String, String> {
        let f = self.path(p)?;
        if f.is_dir() {
            let mut v: Vec<_> = fs::read_dir(&f).map_err(|e| e.to_string())?.flatten().map(|e| { let d = e.path().is_dir(); format!("{}{}", e.file_name().to_string_lossy(), if d { "/" } else { "" }) }).collect();
            v.sort();
            return Ok(v.join("\n"));
        }
        let b = fs::read(&f).map_err(|e| e.to_string())?;
        let t = String::from_utf8_lossy(&b);
        let tot = t.lines().count();
        let o: Vec<_> = t.lines().enumerate().skip(from - 1).take(lines).map(|(i, l)| format!("{}\t{l}", i + 1)).collect();
        Ok(format!("{}{}", o.join("\n"), if from - 1 + o.len() < tot { format!("\n[{tot} lines in total]") } else { String::new() }))
    }

    fn edit(&self, p: &str, old: &str, new: &str) -> Result<String, String> {
        let f = self.path(p)?;
        let t = fs::read_to_string(&f).map_err(|e| e.to_string())?;
        if old.is_empty() { return Err("old is empty".into()); }
        let out = match t.matches(old).count() {
            1 => t.replacen(old, new, 1),
            0 => { // same lines, different spaces at the sides: accepted only if the place is unique
                let (ls, os): (Vec<_>, Vec<_>) = (t.lines().collect(), old.trim_matches('\n').lines().map(str::trim).collect());
                let hits: Vec<_> = if os.is_empty() || ls.len() < os.len() { vec![] } else { (0..=ls.len() - os.len()).filter(|&i| os.iter().enumerate().all(|(k, o)| ls[i + k].trim() == *o)).collect() };
                if hits.len() != 1 { return Err(if hits.is_empty() { "old text not found: read the file again".into() } else { format!("old text found {} times: add more lines", hits.len()) }); }
                let i = hits[0];
                let ind = |s: &str| s.len() - s.trim_start().len();
                let (have, want) = (ind(ls[i]), ind(old.trim_matches('\n').lines().next().unwrap_or("")));
                let pad = if have > want { &ls[i][..have - want] } else { "" };
                let nw: Vec<_> = new.trim_matches('\n').lines().map(|l| if l.trim().is_empty() { String::new() } else { format!("{pad}{l}") }).collect();
                let mut v: Vec<String> = ls[..i].iter().map(|s| s.to_string()).collect();
                v.extend(nw); v.extend(ls[i + os.len()..].iter().map(|s| s.to_string()));
                v.join("\n") + if t.ends_with('\n') { "\n" } else { "" }
            }
            k => return Err(format!("old text found {k} times: add more lines")),
        };
        fs::write(&f, out).map_err(|e| e.to_string())?;
        Ok("edited".into())
    }

    /// Runs isolated: sees only /usr (read-only) and the working folder as /w. No network unless requested.
    pub fn sh(&self, cmd: &[&str], timeout: u64) -> (i32, String) {
        let mut c = Command::new("bwrap");
        c.args(sistema()).args(["--ro-bind-try", "/etc/ld.so.cache", "/etc/ld.so.cache", "--ro-bind-try", "/etc/alternatives", "/etc/alternatives", "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/home",
            "--unshare-all", "--die-with-parent", "--new-session", "--clearenv", "--setenv", "PATH", "/usr/bin:/opt/mio", "--setenv", "HOME", "/tmp", "--setenv", "LANG", "C.UTF-8", "--setenv", "PYTHONDONTWRITEBYTECODE", "1"]);
        match &self.tmp { Some(t) => { c.arg("--bind").arg(t).arg("/tmp"); } None => { c.args(["--tmpfs", "/tmp"]); } }
        if self.net { c.args(["--share-net", "--ro-bind-try", "/etc/resolv.conf", "/etc/resolv.conf", "--ro-bind-try", "/etc/ssl", "/etc/ssl", "--ro-bind-try", "/etc/ca-certificates", "/etc/ca-certificates"]); }
        for n in PROGRAMMI { if let Some(p) = programma(n) { c.arg("--ro-bind").arg(p).arg(format!("/opt/mio/{n}")); } }
        // the Rust toolchain lives in the home folder: visible read-only, without credentials
        if let Some((bin, reg)) = rust() { c.arg("--ro-bind").arg(&bin).args(["/opt/rust", "--setenv", "PATH", "/usr/bin:/opt/mio:/opt/rust/bin", "--setenv", "CARGO_HOME", "/tmp/cargo"]); if reg.is_dir() { c.arg("--ro-bind").arg(&reg).arg("/tmp/cargo/registry"); } }
        c.arg(if self.sola_lettura { "--ro-bind" } else { "--bind" }).arg(&self.root).args(["/w", "--chdir", "/w", "--", "prlimit", "--as=6000000000", "--nproc=512", "--fsize=300000000", "--"]).args(cmd);
        let mut k = match c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() { Ok(k) => k, Err(e) => return (127, format!("bwrap: {e}")) };
        let rd = |mut r: Box<dyn Read + Send>| std::thread::spawn(move || { let (mut keep, mut b) = (vec![], [0u8; 8192]); while let Ok(n) = r.read(&mut b) { if n == 0 { break; } if keep.len() < 400_000 { keep.extend_from_slice(&b[..n]); } } keep });
        let (o, e) = (rd(Box::new(k.stdout.take().unwrap())), rd(Box::new(k.stderr.take().unwrap())));
        let t0 = Instant::now();
        let mut code = 124;
        loop {
            match k.try_wait() { Ok(Some(s)) => { code = s.code().unwrap_or(-1); break } Err(_) => break, _ => {} }
            if self.ferma.tirata() { k.kill().ok(); k.wait().ok(); code = 130; break; }
            if t0.elapsed() > Duration::from_secs(timeout) { k.kill().ok(); k.wait().ok(); break; }
            std::thread::sleep(Duration::from_millis(15));
        }
        let mut s = String::from_utf8_lossy(&o.join().unwrap_or_default()).into_owned();
        s.push_str(&String::from_utf8_lossy(&e.join().unwrap_or_default()));
        if code == 124 { s.push_str(&format!("\n[stopped after {timeout}s]")); }
        (code, s)
    }
}

/// /usr and the top folders as this distribution lays them out: links on most, real folders on a few.
pub fn sistema() -> Vec<String> {
    let mut v: Vec<String> = ["--ro-bind", "/usr", "/usr"].map(String::from).into();
    for d in ["/bin", "/sbin", "/lib", "/lib64"] {
        if let Ok(l) = std::fs::read_link(d) { v.extend(["--symlink".into(), l.to_string_lossy().into_owned(), d.into()]); }
        else if Path::new(d).is_dir() { v.extend(["--ro-bind".into(), d.into(), d.into()]); }
    }
    v
}

/// Does the fence work on this computer? Without it the agent does not run commands at all.
pub fn recinto() -> Result<(), String> {
    let mut c = Command::new("bwrap"); c.args(sistema()).args(["--proc", "/proc", "--dev", "/dev", "--unshare-all", "--die-with-parent", "--", "prlimit", "--version"]).stdin(Stdio::null());
    match c.output() {
        Ok(o) if o.status.success() => Ok(()),
        Err(_) => Err(tr!("manca bubblewrap, che isola i comandi dell'agente: installa il pacchetto \"bubblewrap\"", "bubblewrap is missing, it isolates the agent's commands: install the \"bubblewrap\" package").into()),
        Ok(o) => Err(tr!("bubblewrap non riesce a isolare i comandi su questo sistema (su Ubuntu recente vedi il README): {}", "bubblewrap cannot isolate commands on this system (on recent Ubuntu see the README): {}", String::from_utf8_lossy(&o.stderr).trim())),
    }
}

#[cfg(test)]
mod t {
    use super::*;
    fn b(n: &str) -> Box_ { let r = std::env::temp_dir().join(format!("tizzone-{n}-{}", std::process::id())); fs::remove_dir_all(&r).ok(); fs::create_dir_all(&r).unwrap(); Box_ { root: r, net: false, timeout: 3, max_out: 4000, ferma: Default::default(), sola_lettura: false, tmp: None } }
    fn c(n: &str, a: Value) -> Call { Call { id: "1".into(), name: n.into(), args: a.to_string() } }
    #[test] fn resta_nella_cartella() {
        let b = b("path"); std::os::unix::fs::symlink("/etc", b.root.join("fuga")).unwrap();
        for p in ["../x", "/etc/passwd", "a/../../x", "fuga/passwd", "fuga/nuovo"] { assert!(b.call(&c("read", json!({"path":p}))).starts_with("error"), "{p}"); assert!(b.call(&c("write", json!({"path":p,"content":"x"}))).starts_with("error"), "{p}"); }
    }
    #[test] fn scrive_modifica_legge() {
        let b = b("edit"); b.call(&c("write", json!({"path":"d/a.py","content":"def f():\n    if x:\n        return 1\n"})));
        assert_eq!(b.call(&c("edit", json!({"path":"d/a.py","old":"if x:\n    return 1","new":"if y:\n    return 2"}))), "edited");
        assert_eq!(fs::read_to_string(b.root.join("d/a.py")).unwrap(), "def f():\n    if y:\n        return 2\n");
        assert!(b.call(&c("edit", json!({"path":"d/a.py","old":"zzz","new":""}))).starts_with("error"));
        assert!(b.call(&c("search", json!({"text":"return"}))).contains("a.py:3"));
    }
    #[test] fn tmp_che_resta() { let mut b = b("tmp"); b.call(&c("run", json!({"cmd":"echo 1 > /tmp/x"}))); assert!(!b.call(&c("run", json!({"cmd":"cat /tmp/x"}))).starts_with("exit 0")); let p = Provvisoria::nuova().unwrap(); b.tmp = Some(p.0.clone()); b.call(&c("run", json!({"cmd":"echo 1 > /tmp/x"}))); assert!(b.call(&c("run", json!({"cmd":"cat /tmp/x"}))).starts_with("exit 0")); let q = p.0.clone(); drop(p); assert!(!q.exists()); }
    #[test] fn sola_lettura() { let mut b = b("sl"); fs::write(b.root.join("a"), "1").unwrap(); b.sola_lettura = true; for x in [c("write", json!({"path":"a","content":"2"})), c("edit", json!({"path":"a","old":"1","new":"2"})), c("run", json!({"cmd":"echo 2 > a"}))] { b.call(&x); } assert_eq!(fs::read_to_string(b.root.join("a")).unwrap(), "1"); }
    #[test] fn isolamento() {
        let b = b("box");
        assert!(b.call(&c("run", json!({"cmd":"echo ciao; pwd"}))).starts_with("exit 0\nciao\n/w"));
        assert!(!b.call(&c("run", json!({"cmd":"ls /home /mnt /root"}))).contains(std::env::var("USER").as_deref().unwrap_or("root ")));
        assert!(!b.call(&c("run", json!({"cmd":"python3 -c 'import socket;socket.create_connection((\"1.1.1.1\",80),2)'"}))).starts_with("exit 0"));
        assert!(b.call(&c("run", json!({"cmd":"sleep 9"}))).contains("stopped"));
    }
}
