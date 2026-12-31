//! What stays on disk, only on this computer: preferences, rules, conversations and copies of the files for undo.
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn casa() -> PathBuf { PathBuf::from(std::env::var_os("HOME").unwrap_or_default()) }
pub fn dati() -> PathBuf { let d = casa().join(".local/share/tizzone"); fs::DirBuilder::new().recursive(true).mode(0o700).create(&d).ok(); d }

fn scrivi(p: &Path, t: &str) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(d) = p.parent() { fs::DirBuilder::new().recursive(true).mode(0o700).create(d)?; }
    let n = p.with_extension("nuovo"); // aside first, then in place: never half a file
    fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&n)?.write_all(t.as_bytes())?;
    fs::rename(n, p)
}

// ---- preferences and rules
fn pref_file() -> PathBuf { casa().join(".config/tizzone/preferenze.json") }
pub fn pref(k: &str) -> Value { fs::read_to_string(pref_file()).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).map(|v| v[k].clone()).unwrap_or(Value::Null) }
pub fn salva_pref(k: &str, v: Value) {
    let mut p = fs::read_to_string(pref_file()).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).filter(Value::is_object).unwrap_or(json!({}));
    p[k] = v; scrivi(&pref_file(), &format!("{p:#}")).ok();
}
fn istr_file(nome: &str) -> PathBuf { casa().join(format!(".config/tizzone/istruzioni-{}.md", nome.to_lowercase().replace(' ', "-"))) }
pub fn istruzioni(nome: &str) -> String { fs::read_to_string(istr_file(nome)).unwrap_or_default().trim().to_string() }
pub fn salva_istruzioni(nome: &str, t: &str) -> std::io::Result<()> { scrivi(&istr_file(nome), t.trim()) }

// ---- conversations
pub struct Voce { pub file: PathBuf, pub titolo: String, pub quando: String }
pub fn nuova() -> PathBuf {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    dati().join(format!("sessioni/{t}.json"))
}
pub fn salva(f: &Path, dir: &Path, m: &[Value]) {
    let Some(t) = m.iter().find(|x| x["role"] == "user").and_then(|x| x["content"].as_str()) else { return };
    let titolo: String = crate::skill::stacca(t).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(90).collect();
    scrivi(f, &json!({"cartella": dir, "titolo": titolo, "messaggi": m}).to_string()).ok();
}
/// The conversations of this folder, newest first.
pub fn elenco(dir: &Path) -> Vec<Voce> {
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(dati().join("sessioni")).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "json")).filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    v.sort(); v.reverse();
    v.into_iter().filter_map(|(t, f)| {
        let j: Value = serde_json::from_str(&fs::read_to_string(&f).ok()?).ok()?;
        (j["cartella"].as_str().map(Path::new) == Some(dir)).then(|| Voce { titolo: j["titolo"].as_str().unwrap_or("").into(), quando: fa(t.elapsed().map(|d| d.as_secs()).unwrap_or(0)), file: f })
    }).take(30).collect()
}
fn fa(s: u64) -> String { match s { 0..=59 => tr!("adesso", "just now").into(), 60..=3599 => tr!("{} min fa", "{} min ago", s / 60), 3600..=86399 => tr!("{} h fa", "{} h ago", s / 3600), 86400..=172799 => tr!("ieri", "yesterday").into(), _ => tr!("{} giorni fa", "{} days ago", s / 86400) } }
pub fn carica(f: &Path) -> Option<Vec<Value>> { serde_json::from_str::<Value>(&fs::read_to_string(f).ok()?).ok()?["messaggi"].as_array().cloned() }

// ---- undo: a separate git history, outside the folder; the user's .git is never touched
pub struct Copie { git: PathBuf, dir: PathBuf }
#[derive(Clone, Debug, PartialEq)]
pub struct Turno { pub prima: String, pub dopo: String }

const FILE_MAX: usize = 20_000;
const BYTE_MAX: u64 = 1_500_000_000;

impl Copie {
    /// None if the folder is too big to be copied at every turn.
    pub fn apri(dir: &Path) -> Option<Copie> { Self::in_(&dati().join("copie"), dir) }
    fn in_(base: &Path, dir: &Path) -> Option<Copie> {
        let (mut n, mut b, mut pila) = (0, 0, vec![dir.to_path_buf()]);
        while let Some(d) = pila.pop() {
            for e in fs::read_dir(d).ok()?.flatten() {
                let Ok(t) = e.file_type() else { continue };
                if t.is_dir() { if e.file_name() != ".git" { pila.push(e.path()); } } else { n += 1; b += e.metadata().map(|m| m.len()).unwrap_or(0); }
                if n > FILE_MAX || b > BYTE_MAX { return None; }
            }
        }
        let nome: String = dir.display().to_string().bytes().fold(0xcbf29ce484222325u64, |h, x| (h ^ x as u64).wrapping_mul(0x100000001b3)).to_string();
        let c = Copie { git: base.join(format!("{nome}.git")), dir: dir.into() };
        if !c.git.join("HEAD").is_file() {
            fs::DirBuilder::new().recursive(true).mode(0o700).create(&c.git).ok()?;
            c.git(&["init", "-q"])?;
        }
        fs::create_dir_all(c.git.join("info")).ok()?;
        fs::write(c.git.join("info/attributes"), "* -text -filter -ident\n").ok()?; // files are stored byte by byte
        Some(c)
    }
    fn git(&self, a: &[&str]) -> Option<Vec<u8>> {
        let o = Command::new("git").arg("--git-dir").arg(&self.git).arg("--work-tree").arg(&self.dir).args(["-c", "core.autocrlf=false", "-c", "core.hooksPath=/dev/null", "-c", "commit.gpgsign=false", "-c", "core.fsmonitor=false", "-c", "gc.auto=0", "-c", "core.quotepath=false"]).args(a)
            .current_dir(&self.dir).envs([("GIT_CONFIG_GLOBAL", "/dev/null"), ("GIT_CONFIG_NOSYSTEM", "1"), ("GIT_AUTHOR_NAME", "tizzone"), ("GIT_AUTHOR_EMAIL", "tizzone@localhost"), ("GIT_COMMITTER_NAME", "tizzone"), ("GIT_COMMITTER_EMAIL", "tizzone@localhost")])
            .env_remove("GIT_DIR").env_remove("GIT_INDEX_FILE").env_remove("GIT_WORK_TREE").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        o.status.success().then_some(o.stdout)
    }
    pub fn foto(&self) -> Option<String> {
        self.git(&["add", "-A", "-f", "--ignore-errors", "--", ".", ":(exclude,glob)**/node_modules/**", ":(exclude,glob)**/target/**", ":(exclude,glob)**/.venv/**"])?;
        self.git(&["commit", "-q", "--allow-empty", "--no-verify", "-m", "turno"])?;
        Some(String::from_utf8(self.git(&["rev-parse", "HEAD"])?).ok()?.trim().into())
    }
    /// The files that differ from how they were in `prima`.
    pub fn cambiati(&self, prima: &str) -> Vec<String> {
        let Some(ora) = self.foto() else { return vec![] };
        self.git(&["diff", "--no-renames", "--name-only", "-z", prima, &ora]).map(|d| String::from_utf8_lossy(&d).split('\0').filter(|x| !x.is_empty()).map(String::from).collect()).unwrap_or_default()
    }
    fn contenuto(&self, c: &str, f: &str) -> Option<Vec<u8>> { self.git(&["cat-file", "blob", &format!("{c}:{f}")]) }
    /// Puts the files changed in the turn back as they were. The ones you touched later stay as they are.
    /// Returns (restored, left alone).
    pub fn annulla(&self, t: &Turno) -> Option<(Vec<String>, Vec<String>)> {
        let d = String::from_utf8(self.git(&["diff", "--no-renames", "--name-status", "-z", &t.prima, &t.dopo])?).ok()?;
        let p: Vec<&str> = d.split('\0').filter(|x| !x.is_empty()).collect();
        let (mut si, mut no) = (vec![], vec![]);
        for x in p.chunks(2).filter(|x| x.len() == 2) {
            let (stato, f) = (x[0], x[1]); let via = self.dir.join(f);
            if via.symlink_metadata().is_ok_and(|m| !m.is_file()) { no.push(f.into()); continue; }
            if fs::read(&via).ok() != (if stato == "D" { None } else { self.contenuto(&t.dopo, f) }) { no.push(f.into()); continue; }
            let ok = if stato == "A" { let r = fs::remove_file(&via).is_ok(); let mut d = via.parent(); while let Some(q) = d.filter(|q| *q != self.dir) { if fs::remove_dir(q).is_err() { break; } d = q.parent(); } r }
                else { self.contenuto(&t.prima, f).is_some_and(|b| { if let Some(d) = via.parent() { fs::create_dir_all(d).ok(); } fs::write(&via, b).is_ok() }) };
            if ok { si.push(f.into()) } else { no.push(f.into()) }
        }
        Some((si, no))
    }
}

#[cfg(test)]
mod t {
    use super::*;
    fn prova(n: &str) -> (PathBuf, PathBuf) { let b = std::env::temp_dir().join(format!("tizzone-s-{n}-{}", std::process::id())); fs::remove_dir_all(&b).ok(); let d = b.join("progetto"); fs::create_dir_all(d.join("sotto")).unwrap(); (b.join("copie"), d) }
    #[test] fn annulla_rimette_tutto() {
        for con_git in [false, true] {
            let (b, d) = prova(if con_git { "git" } else { "nudo" });
            if con_git { Command::new("git").args(["init", "-q"]).current_dir(&d).status().unwrap(); fs::write(d.join(".gitignore"), "segreto\n").unwrap(); }
            let testa = fs::read(d.join(".git/HEAD")).ok();
            fs::write(d.join("a.txt"), "uno\r\ndue").unwrap(); fs::write(d.join("sotto/b.bin"), [0u8, 255, 7]).unwrap(); fs::write(d.join("via.txt"), "ciao").unwrap(); fs::write(d.join("segreto"), "s").unwrap(); fs::write(d.join("mio.txt"), "1").unwrap();
            let c = Copie::in_(&b, &d).unwrap(); let prima = c.foto().unwrap();
            fs::write(d.join("a.txt"), "cambiato").unwrap(); fs::remove_file(d.join("via.txt")).unwrap(); fs::create_dir_all(d.join("nuova/x")).unwrap(); fs::write(d.join("nuova/x/c.txt"), "c").unwrap(); fs::write(d.join("segreto"), "s2").unwrap(); fs::write(d.join("mio.txt"), "2").unwrap();
            let t = Turno { prima, dopo: c.foto().unwrap() };
            fs::write(d.join("mio.txt"), "tocco dell'utente").unwrap();
            let (si, no) = c.annulla(&t).unwrap();
            assert_eq!(no, ["mio.txt"]); assert_eq!(si.len(), 4);
            assert_eq!(fs::read(d.join("a.txt")).unwrap(), b"uno\r\ndue"); assert_eq!(fs::read(d.join("sotto/b.bin")).unwrap(), [0, 255, 7]); assert_eq!(fs::read(d.join("via.txt")).unwrap(), b"ciao"); assert_eq!(fs::read(d.join("segreto")).unwrap(), b"s");
            assert!(!d.join("nuova").exists()); assert_eq!(fs::read(d.join("mio.txt")).unwrap(), b"tocco dell'utente"); assert_eq!(fs::read(d.join(".git/HEAD")).ok(), testa);
            fs::remove_dir_all(b.parent().unwrap()).unwrap();
        }
    }
}
