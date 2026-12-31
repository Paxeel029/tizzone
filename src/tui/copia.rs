//! Mouse selection and copy. Dragging selects, on release the text is already in the clipboard: without margins,
//! without graphic marks and with the lines broken by the screen joined again.
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;
use unicode_width::UnicodeWidthChar;

/// A line that continues the one above carries an invisible mark: removing an effect nobody uses changes nothing on screen.
const CON_SPAZIO: Modifier = Modifier::RAPID_BLINK;
const ATTACCATA: Modifier = Modifier::HIDDEN;
pub fn continua(spazio: bool) -> Style { Style::new().remove_modifier(if spazio { CON_SPAZIO } else { ATTACCATA }) }

/// Where the conversation is on screen: area, total lines, text width.
#[derive(Clone, Copy)]
pub struct Vista { pub r: Rect, pub n: usize, pub l: usize }

/// Points as (line, column) of the conversation, not of the screen: scrolling does not move the selection. `a` is included.
pub struct Sel { pub da: (usize, usize), pub a: (usize, usize), pub giu: bool, pub mouse: (u16, u16), pub mosso: bool, pub in_fondo: bool, pub blocchi: usize }
impl Sel { pub fn ordine(&self) -> ((usize, usize), (usize, usize)) { if self.da <= self.a { (self.da, self.a) } else { (self.a, self.da) } } }
pub struct Clic { pub quando: Instant, pub dove: (usize, usize), pub volte: u8 }

fn testo(r: &Line) -> String { r.spans.iter().map(|s| s.content.as_ref()).collect() }

/// How many leading columns are margin or graphic mark.
fn margine(t: &str, continua: bool) -> usize {
    if t.starts_with("  ▏ ") || t.starts_with("  │ ") { return 4; }
    if t.starts_with("› ") || t.starts_with("✕ ") { return 2; }
    let n = t.len() - t.trim_start_matches(' ').len();
    if continua { n } else { n.min(2) }
}

/// The piece between two columns; a wide character counts even if only half of it was touched.
fn taglia(t: &str, da: usize, a: usize) -> String {
    let mut x = 0; let mut o = String::new();
    for c in t.chars() { let w = c.width().unwrap_or(0); if x + w.max(1) > da && x <= a { o.push(c); } x += w; }
    o
}

pub fn estrai(r: &[Line], da: (usize, usize), a: (usize, usize)) -> String {
    let mut o = String::new();
    for i in da.0..=a.0.min(r.len().saturating_sub(1)) {
        let Some(l) = r.get(i) else { break };
        let t = testo(l); let via = l.style.sub_modifier; let cont = via.intersects(CON_SPAZIO | ATTACCATA);
        let p = margine(&t, cont).max(if i == da.0 { da.1 } else { 0 });
        let s = taglia(&t, p, if i == a.0 { a.1 } else { usize::MAX });
        if i > da.0 { if !cont { o.push('\n'); } else if via.contains(CON_SPAZIO) { o.push(' '); } }
        o.push_str(s.trim_end());
        // a code line broken halfway may have real spaces at the end
        if r.get(i + 1).is_some_and(|x| i < a.0 && x.style.sub_modifier.contains(ATTACCATA)) { o.push_str(&s[s.trim_end().len()..]); }
    }
    o.trim_matches('\n').to_string()
}

/// The word under the pointer; paths and addresses stay whole.
pub fn parola(r: &Line, col: usize) -> Option<(usize, usize)> {
    let buono = |c: char| c.is_alphanumeric() || "@-./_~?&=%+#:".contains(c);
    let mut x = 0; let mut v = vec![];
    for c in r.spans.iter().flat_map(|s| s.content.chars()) { let w = c.width().unwrap_or(0); v.push((c, x, x + w.max(1) - 1)); x += w; }
    let k = v.iter().position(|c| c.1 <= col && col <= c.2)?;
    if !buono(v[k].0) { return None; }
    let (mut i, mut j) = (k, k);
    while i > 0 && buono(v[i - 1].0) { i -= 1; }
    while j + 1 < v.len() && buono(v[j + 1].0) { j += 1; }
    while j > k && ".:?".contains(v[j].0) { j -= 1; } // trailing punctuation is not part of the word
    Some((v[i].1, v[j].2))
}

/// The whole line as it was before the screen broke it.
pub fn riga_intera(r: &[Line], i: usize) -> (usize, usize) {
    let cont = |k: usize| r.get(k).is_some_and(|l| l.style.sub_modifier.intersects(CON_SPAZIO | ATTACCATA));
    let (mut a, mut b) = (i, i);
    while a > 0 && cont(a) { a -= 1; }
    while cont(b + 1) { b += 1; }
    (a, b)
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3).flat_map(|c| { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        (0..4).map(move |i| if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }) }).collect()
}

/// To the clipboard with wl-copy; where it is missing (for example over ssh) it asks the terminal. False if it cannot tell whether it worked.
pub fn copia(t: &str) -> bool {
    let con = |arg: &[&str]| -> bool {
        let Ok(mut k) = Command::new("wl-copy").args(arg).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
        let ok = k.stdin.take().is_some_and(|mut i| i.write_all(t.as_bytes()).is_ok());
        k.wait().is_ok_and(|s| s.success()) && ok
    };
    if std::env::var_os("WAYLAND_DISPLAY").is_some() && con(&["--type", "text/plain;charset=utf-8"]) { con(&["--primary", "--type", "text/plain;charset=utf-8"]); return true; }
    let mut o = std::io::stdout();
    write!(o, "\x1b]52;c;{}\x07", base64(t.as_bytes())).and_then(|_| o.flush()).is_ok()
}

#[cfg(test)]
mod t {
    use super::*;
    use super::super::testo::markdown;
    fn tutto(t: &str, l: usize) -> String { let r = markdown(t, l, (200, 100, 50)); estrai(&r, (0, 0), (r.len() - 1, usize::MAX)) }
    #[test] fn righe_spezzate_tornano_intere() {
        let t = "Una frase abbastanza lunga da andare a capo piu' volte in una finestra stretta.";
        for l in [12, 20, 33, 200] { assert_eq!(tutto(t, l), t); }
        assert_eq!(tutto("https://esempio.it/un/indirizzo/lunghissimo/senza/spazi", 20), "https://esempio.it/un/indirizzo/lunghissimo/senza/spazi");
        assert_eq!(tutto("prima\n\nseconda", 40), "prima\n\nseconda");
    }
    #[test] fn codice_pulito() {
        let c = "def f(x):\n    if x:\n        return \"una stringa piuttosto lunga   con spazi\"\n    return 0";
        for l in [18, 30, 100] { assert_eq!(tutto(&format!("```python\n{c}\n```"), l), format!("  python\n{c}")); }
    }
    #[test] fn elenco() { assert_eq!(tutto("- uno due tre quattro cinque\n- sei", 16), "• uno due tre quattro cinque\n• sei"); }
    #[test] fn pezzo_e_largo() {
        let r = [Line::from("  ab日本cd")];
        assert_eq!(estrai(&r, (0, 3), (0, 5)), "b日"); assert_eq!(estrai(&r, (0, 5), (0, 6)), "日本");
        assert_eq!(parola(&Line::from("  apri src/main.rs: ok"), 9), Some((7, 17))); assert_eq!(parola(&Line::from("a  b"), 1), None);
    }
    #[test] fn b64() { for (a, b) in [("", ""), ("a", "YQ=="), ("ab", "YWI="), ("abc", "YWJj"), ("è", "w6g=")] { assert_eq!(base64(a.as_bytes()), b); } }
}
