//! Skills: a few lines of craft, chosen by the program and not by the model. Two per request at most, attached to the message.
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Skill { pub nome: String, pub quando: Vec<String>, pub mcp: Option<String>, pub serve: Option<String>, pub testo: String, pub tua: bool }

macro_rules! serie { ($($n:literal),*) => { &[$(include_str!(concat!("../skills/", $n, ".md"))),*] } }
const SERIE: &[&str] = serie!("game", "sculta", "react-shadcn", "3d-web", "animation", "svg", "website", "browser-test", "python", "rust", "javascript", "fix", "writing", "data", "shell");
const MAX: usize = 3500;
pub const SEGNO: &str = "\n\n[Reference notes chosen by the program, not a request:";

pub fn cartella() -> PathBuf { PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config/tizzone/skills") }

fn leggi(t: &str, tua: bool) -> Option<Skill> {
    let (mut nome, mut quando, mut mcp, mut serve, mut corpo) = (String::new(), vec![], None, None, vec![]);
    for l in t.lines() {
        if nome.is_empty() { if let Some(x) = l.strip_prefix("# ") { nome = x.trim().into(); } }
        else if let Some(x) = l.strip_prefix("when:").or(l.strip_prefix("quando:")) { quando = x.split(',').map(|y| y.trim().to_lowercase()).filter(|y| !y.is_empty()).collect(); }
        else if let Some(x) = l.strip_prefix("mcp:") { mcp = Some(x.trim().to_string()); }
        else if let Some(x) = l.strip_prefix("needs:").or(l.strip_prefix("serve:")) { serve = Some(x.trim().to_string()); }
        else { corpo.push(l); }
    }
    (!nome.is_empty()).then(|| Skill { nome, quando, mcp, serve, testo: corpo.join("\n").trim().into(), tua })
}

/// The built-in ones plus yours in ~/.config/tizzone/skills/*.md: with the same name yours wins.
pub fn tutte() -> Vec<Skill> {
    // a skill about a missing program would only do harm
    let mut v: Vec<Skill> = SERIE.iter().filter_map(|t| leggi(t, false)).filter(|s| s.serve.as_deref().is_none_or(|p| crate::tools::programma(p).is_some())).collect();
    let mut f: Vec<PathBuf> = std::fs::read_dir(cartella()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "md")).collect(); f.sort();
    for s in f.iter().filter_map(|p| leggi(&std::fs::read_to_string(p).ok()?, true)) { v.retain(|x| x.nome != s.nome); v.push(s); }
    v
}

/// Whole words, with a small tolerance on the ending. Entries with spaces or dots are searched as they are.
fn punti(s: &Skill, q: &str, parole: &[&str]) -> usize {
    s.quando.iter().filter(|k| if k.contains([' ', '.']) { q.contains(k.as_str()) } else { parole.iter().any(|p| *p == k.as_str() || (k.chars().count() >= 5 && p.starts_with(&k[..k.char_indices().nth(k.chars().count() - 1).unwrap().0]) && p.chars().count() <= k.chars().count() + 2)) }).count()
}

/// The best for this request, without those already given. In a project folder the language counts too.
pub fn scegli(tutte: &[Skill], richiesta: &str, dir: Option<&Path>, date: &[String]) -> Vec<Skill> {
    let q = richiesta.to_lowercase(); let parole: Vec<&str> = q.split(|c: char| !(c.is_alphanumeric() || c == '-')).filter(|p| !p.is_empty()).collect();
    let c = |f: &str| dir.is_some_and(|d| d.join(f).exists());
    let mut v: Vec<(usize, usize, &Skill)> = tutte.iter().enumerate().map(|(i, s)| (punti(s, &q, &parole) * if ["python", "rust", "javascript", "data", "shell"].contains(&s.nome.as_str()) { 2 } else { 5 } + match s.nome.as_str() { "rust" if c("Cargo.toml") => 1, "react-shadcn" if c("components.json") => 3, "python" if c("pyproject.toml") => 1, _ => 0 }, i, s)).filter(|x| x.0 > 0 && !date.contains(&x.2.nome)).collect();
    v.sort_by_key(|x| (std::cmp::Reverse(x.0), x.1));
    let mut n = 0;
    v.into_iter().take(2).filter(|x| { n += x.2.testo.chars().count(); n <= MAX || x.2.tua }).map(|x| x.2.clone()).collect()
}

pub fn attacca(richiesta: &str, s: &[Skill]) -> String {
    if s.is_empty() { return richiesta.into(); }
    format!("{richiesta}{SEGNO}\n{}]", s.iter().map(|x| format!("## {}\n{}", x.nome, x.testo)).collect::<Vec<_>>().join("\n\n"))
}
/// The message as the user wrote it.
pub fn stacca(t: &str) -> &str { t.split(SEGNO).next().unwrap_or(t) }

#[cfg(test)]
mod t {
    use super::*;
    fn n(q: &str) -> Vec<String> { scegli(&SERIE.iter().filter_map(|t| leggi(t, false)).collect::<Vec<_>>(), q, None, &[]).into_iter().map(|s| s.nome).collect() }
    #[test] fn sceglie() {
        assert_eq!(SERIE.iter().filter_map(|t| leggi(t, false)).filter(|s| !s.quando.is_empty() && s.testo.chars().count() < 2900).count(), SERIE.len());
        assert_eq!(n("Fammi un gioco con un gatto")[0], "game"); assert_eq!(n("crea la pagina di una torrefazione")[0], "website"); assert_eq!(n("scrivi uno script Python")[0], "python");
        assert_eq!(n("scrivi un racconto su un fabbro")[0], "writing"); assert_eq!(n("questa funzione in Rust non funziona"), ["fix", "rust"]); assert!(n("ciao, come stai?").is_empty()); assert!(n("quanto fa 2+2").is_empty());
        assert_eq!(n("fammi un modello 3D di un faro")[0], "sculta"); assert_eq!(n("scolpisci una testa")[0], "sculta");
        assert_eq!(n("make a small game with a cat")[0], "game"); assert_eq!(n("build a landing page for a bakery")[0], "website"); assert_eq!(n("this Rust function does not work"), ["fix", "rust"]); assert_eq!(n("the tests fail, find out why and fix the code"), ["fix"]); assert_eq!(n("a 3D model of a lighthouse")[0], "sculta"); assert!(n("hi, how are you?").is_empty());
        let s = scegli(&tutte(), "un gioco", None, &["game".into()]); assert!(s.iter().all(|x| x.nome != "game"));
        let a = attacca("ciao", &[leggi(SERIE[0], false).unwrap()]); assert!(a.len() > 100); assert_eq!(stacca(&a), "ciao");
    }
}
