//! From the models' text to screen lines: essential Markdown, colored code, wrapping between words.
use super::fuoco::{colore, mescola, CENERE};
use crate::modelli::Rgb;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar;

pub type Pezzi = Vec<(String, Style)>;

/// Drops control characters: a model must not be able to command the terminal.
pub fn pulisci(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() { match c { '\n' => o.push('\n'), '\t' => o.push_str("    "), c if c.is_control() => {} c => o.push(c) } }
    o
}
pub fn largo(s: &str) -> usize { s.chars().map(|c| c.width().unwrap_or(0)).sum() }
pub fn accorcia(s: &str, max: usize) -> String {
    if largo(s) <= max { return s.into(); }
    let (mut o, mut n) = (String::new(), 0);
    for c in s.chars() { let w = c.width().unwrap_or(0); if n + w + 1 > max { break; } n += w; o.push(c); }
    o + "…"
}
pub fn grigio() -> Style { Style::new().fg(colore(CENERE)) }

/// Wraps. `prima` and `poi` are the indents of the first line and of the next ones. `secco` breaks anywhere (code).
pub fn a_capo(p: &Pezzi, l: usize, prima: &[Span<'static>], poi: &[Span<'static>], secco: bool) -> Vec<Line<'static>> {
    let lp = |v: &[Span]| v.iter().map(|s| largo(&s.content)).sum::<usize>();
    let cs: Vec<(char, Style)> = p.iter().flat_map(|(s, st)| s.chars().map(move |c| (c, *st))).collect();
    let (mut out, mut i, mut spazi) = (vec![], 0, false);
    loop {
        let testa = if out.is_empty() { prima } else { poi };
        let max = l.saturating_sub(lp(testa)).max(4);
        let (mut j, mut n, mut spazio) = (i, 0, None);
        while j < cs.len() {
            let w = cs[j].0.width().unwrap_or(0);
            if n + w > max { break; }
            if cs[j].0 == ' ' && j > i { spazio = Some(j); }
            n += w; j += 1;
        }
        let (fine, dopo) = if j >= cs.len() { (j, j) } else if secco { (j, j) } else if cs[j].0 == ' ' { (j, j + 1) } else { spazio.map(|s| (s, s + 1)).unwrap_or((j, j)) };
        let mut sp: Vec<Span<'static>> = testa.to_vec();
        for &(c, st) in &cs[i..fine] {
            let nuovo = sp.len() == testa.len() || sp.last().is_some_and(|s| s.style != st);
            if nuovo { sp.push(Span::styled(c.to_string(), st)); } else { sp.last_mut().unwrap().content.to_mut().push(c); }
        }
        out.push(if out.is_empty() { Line::from(sp) } else { Line::from(sp).style(super::copia::continua(spazi)) });
        spazi = dopo > fine;
        i = dopo.max(i + 1);
        if i >= cs.len() { break; }
    }
    out
}

/// **bold**, *italic*, `code`, [text](address).
pub fn inline(s: &str, base: Style, acc: Rgb) -> Pezzi {
    let c: Vec<char> = s.chars().collect();
    let (mut o, mut t, mut i): (Pezzi, String, usize) = (vec![], String::new(), 0);
    let cerca = |da: usize, f: &str| { let f: Vec<char> = f.chars().collect(); (da..c.len().saturating_sub(f.len() - 1)).find(|&k| c[k..k + f.len()] == f[..]) };
    let codice = Style::new().fg(colore(mescola(acc, (236, 231, 220), 0.35)));
    while i < c.len() {
        let mut fatto = None;
        if c[i] == '`' {
            if let Some(f) = cerca(i + 1, "`") { fatto = Some((c[i + 1..f].iter().collect::<String>(), codice, f + 1)); }
        } else if c[i] == '*' && c.get(i + 1) == Some(&'*') {
            if let Some(f) = cerca(i + 2, "**").filter(|&f| f > i + 2) { fatto = Some((String::new(), base, f + 2));
                if !t.is_empty() { o.push((std::mem::take(&mut t), base)); }
                o.extend(inline(&c[i + 2..f].iter().collect::<String>(), base.add_modifier(Modifier::BOLD), acc)); } // there can be code inside bold
        } else if c[i] == '*' && c.get(i + 1).is_some_and(|x| !x.is_whitespace()) {
            if let Some(f) = cerca(i + 1, "*").filter(|&f| f > i + 1 && !c[f - 1].is_whitespace()) { fatto = Some((c[i + 1..f].iter().collect(), base.add_modifier(Modifier::ITALIC), f + 1)); }
        } else if c[i] == '[' {
            if let Some(m) = cerca(i + 1, "](") { if let Some(f) = cerca(m + 2, ")") {
                let (a, b): (String, String) = (c[i + 1..m].iter().collect(), c[m + 2..f].iter().collect());
                fatto = Some((if a == b { a } else { format!("{a} ({b})") }, base.add_modifier(Modifier::UNDERLINED), f + 1));
            } }
        }
        match fatto {
            Some((x, st, f)) => { if !t.is_empty() { o.push((std::mem::take(&mut t), base)); } if !x.is_empty() { o.push((x, st)); } i = f; }
            None => { t.push(c[i]); i += 1; }
        }
    }
    if !t.is_empty() { o.push((t, base)); }
    o
}

const CHIAVI: &[&str] = &["fn", "let", "mut", "pub", "struct", "enum", "impl", "trait", "use", "mod", "match", "if", "else", "for", "while", "loop", "in", "return", "break", "continue", "const", "static", "self", "Self", "async", "await", "move", "where", "as", "ref", "type",
    "def", "class", "import", "from", "elif", "try", "except", "finally", "with", "lambda", "yield", "pass", "raise", "and", "or", "not", "is", "None", "True", "False", "global",
    "function", "var", "new", "this", "typeof", "export", "default", "extends", "null", "undefined", "true", "false", "switch", "case", "do", "throw", "catch", "of", "void", "int", "float", "double", "char", "bool", "unsigned", "include", "namespace", "template", "public", "private", "protected",
    "SELECT", "FROM", "WHERE", "JOIN", "ON", "GROUP", "BY", "ORDER", "INSERT", "INTO", "VALUES", "CREATE", "TABLE", "UPDATE", "DELETE", "AND", "OR", "NOT", "NULL", "AS", "LEFT", "INNER", "HAVING", "LIMIT", "PRIMARY", "KEY",
    "then", "fi", "done", "echo", "exit", "esac", "local"];

/// Light colors for a line of code, any language: comments, strings, numbers, keywords.
pub fn codice(r: &str, lingua: &str, acc: Rgb) -> Pezzi {
    let base = Style::new().fg(colore((214, 207, 194)));
    let (testo, numero) = (Style::new().fg(colore((160, 176, 126))), Style::new().fg(colore((176, 152, 176))));
    let chiave = Style::new().fg(colore(mescola(acc, (236, 231, 220), 0.18)));
    let cancelletto = matches!(lingua, "" | "py" | "python" | "sh" | "bash" | "zsh" | "toml" | "yaml" | "yml" | "ruby" | "rb");
    let c: Vec<char> = r.chars().collect();
    let (mut o, mut i): (Pezzi, usize) = (vec![], 0);
    while i < c.len() {
        let da = i;
        let st = if (c[i] == '/' && c.get(i + 1) == Some(&'/')) || (c[i] == '#' && cancelletto) || (lingua == "sql" && c[i] == '-' && c.get(i + 1) == Some(&'-')) {
            i = c.len(); grigio().add_modifier(Modifier::ITALIC)
        } else if matches!(c[i], '"' | '`') || (c[i] == '\'' && c[i + 1..].contains(&'\'')) {
            let q = c[i]; i += 1;
            while i < c.len() && c[i] != q { i += 1 + (c[i] == '\\') as usize; }
            i = (i + 1).min(c.len()); testo
        } else if c[i].is_ascii_digit() {
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '.') { i += 1; } numero
        } else if c[i].is_alphabetic() || c[i] == '_' {
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') { i += 1; }
            if CHIAVI.contains(&c[da..i].iter().collect::<String>().as_str()) { chiave } else { base }
        } else { i += 1; base };
        let s: String = c[da..i].iter().collect();
        match o.last_mut() { Some(u) if u.1 == st => u.0.push_str(&s), _ => o.push((s, st)) }
    }
    o
}

fn tabella(r: &[&str], l: usize, acc: Rgb) -> Vec<Line<'static>> {
    let celle: Vec<Vec<String>> = r.iter().map(|x| x.trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect()).collect();
    let sep = |v: &Vec<String>| v.iter().all(|c| !c.is_empty() && c.chars().all(|x| matches!(x, '-' | ':')));
    let nc = celle.iter().map(Vec::len).max().unwrap_or(0);
    let peso = |s: &str| inline(s, Style::new(), acc).iter().map(|p| largo(&p.0)).sum::<usize>();
    let mut w: Vec<usize> = (0..nc).map(|i| celle.iter().filter(|v| !sep(v)).filter_map(|v| v.get(i)).map(|c| peso(c)).max().unwrap_or(0)).collect();
    let max = l.saturating_sub(2 + 3 * nc.saturating_sub(1)).max(nc * 3);
    while w.iter().sum::<usize>() > max { let i = (0..nc).max_by_key(|&i| w[i]).unwrap(); w[i] -= 1; }
    let mut o = vec![];
    for (n, v) in celle.iter().enumerate() {
        if sep(v) { o.push(Line::from(Span::styled(format!("  {}", w.iter().map(|&k| "─".repeat(k)).collect::<Vec<_>>().join("─┼─")), grigio()))); continue; }
        let st = if n == 0 { Style::new().add_modifier(Modifier::BOLD) } else { Style::new() };
        // every cell wraps in its own column: no text cut off
        let col: Vec<Vec<Line>> = (0..nc).map(|i| a_capo(&inline(v.get(i).map(String::as_str).unwrap_or(""), st, acc), w[i].max(1), &[], &[], false)).collect();
        for k in 0..col.iter().map(Vec::len).max().unwrap_or(1) {
            let mut sp = vec![Span::raw("  ")];
            for i in 0..nc {
                if i > 0 { sp.push(Span::styled(" │ ", grigio())); }
                let pz = col[i].get(k).map(|x| x.spans.clone()).unwrap_or_default();
                let n: usize = pz.iter().map(|s| largo(&s.content)).sum();
                sp.extend(pz); sp.push(Span::raw(" ".repeat(w[i].saturating_sub(n))));
            }
            o.push(Line::from(sp));
        }
    }
    o
}

pub fn markdown(t: &str, l: usize, acc: Rgb) -> Vec<Line<'static>> {
    let t = pulisci(t);
    let r: Vec<&str> = t.trim_matches('\n').split('\n').collect();
    let (mut o, mut i): (Vec<Line>, usize) = (vec![], 0);
    let m = |n: usize| [Span::raw(" ".repeat(n))];
    while i < r.len() {
        let x = r[i]; let s = x.trim_start(); let ind = (x.len() - s.len()).min(12);
        let recinto: String = s.chars().take_while(|c| *c == '`' || *c == '~').collect();
        if recinto.len() >= 3 {
            let lingua = s[recinto.len()..].trim().split_whitespace().next().unwrap_or("").to_lowercase();
            let bordo = || Span::styled("  ▏ ", Style::new().fg(colore(mescola(acc, (20, 19, 17), 0.45))));
            if !lingua.is_empty() { o.push(Line::from(vec![Span::raw("    "), Span::styled(lingua.clone(), grigio())])); }
            i += 1;
            while i < r.len() && !(r[i].trim_start().starts_with(&recinto) && r[i].trim().chars().all(|c| recinto.starts_with(c))) {
                o.extend(a_capo(&codice(r[i], &lingua, acc), l, &[bordo()], &[bordo()], true)); i += 1;
            }
            i += 1; continue;
        }
        if s.starts_with('|') && r.get(i + 1).is_some_and(|y| y.trim().starts_with('|') && y.contains("--")) {
            let da = i; while i < r.len() && r[i].trim_start().starts_with('|') { i += 1; }
            o.extend(tabella(&r[da..i], l, acc)); continue;
        }
        i += 1;
        if s.is_empty() { if o.last().is_some_and(|u| u.width() > 0) { o.push(Line::default()); } continue; }
        let gradi = s.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&gradi) && s[gradi..].starts_with(' ') {
            let st = Style::new().add_modifier(Modifier::BOLD).fg(colore(if gradi < 3 { acc } else { (236, 231, 220) }));
            o.extend(a_capo(&inline(s[gradi..].trim(), st, acc), l, &m(2), &m(2), false)); continue;
        }
        if s.len() >= 3 && ["---", "***", "___"].contains(&s.trim_end()) { o.push(Line::from(Span::styled(format!("  {}", "─".repeat(l.saturating_sub(4).min(40))), grigio()))); continue; }
        if let Some(q) = s.strip_prefix('>') {
            let b = [Span::styled("  │ ", grigio())];
            o.extend(a_capo(&inline(q.trim_start(), grigio().add_modifier(Modifier::ITALIC), acc), l, &b, &b, false)); continue;
        }
        let punto = ["- ", "* ", "+ "].iter().find_map(|p| s.strip_prefix(p)).map(|q| ("•".to_string(), q));
        let cifre = s.chars().take_while(char::is_ascii_digit).count();
        let voce = punto.or_else(|| (cifre > 0 && cifre < 4 && (s[cifre..].starts_with(". ") || s[cifre..].starts_with(") "))).then(|| (s[..=cifre].to_string(), &s[cifre + 2..])));
        if let Some((segno, q)) = voce {
            let testa = [Span::raw(" ".repeat(2 + ind)), Span::styled(format!("{segno} "), Style::new().fg(colore(acc)))];
            o.extend(a_capo(&inline(q.trim_start(), Style::new(), acc), l, &testa, &m(3 + ind + largo(&segno)), false)); continue;
        }
        o.extend(a_capo(&inline(s, Style::new(), acc), l, &m(2 + ind), &m(2 + ind), false));
    }
    while o.last().is_some_and(|u| u.width() == 0) { o.pop(); }
    o
}

#[cfg(test)]
mod t {
    use super::*;
    fn piano(v: Vec<Line>) -> Vec<String> { v.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect()).collect() }
    const A: Rgb = (200, 100, 50);
    #[test] fn a_capo_non_perde_parole() {
        let t = "uno due tre quattro cinque sei sette parolalunghissimasenzaspazi fine";
        for l in 8..60 { let v = a_capo(&vec![(t.into(), Style::new())], l, &[], &[], false); assert!(v.iter().all(|x| x.width() <= l), "{l}"); assert_eq!(piano(v).concat().replace(' ', ""), t.replace(' ', "")); }
    }
    #[test] fn niente_controlli() { assert_eq!(pulisci("a\x1b[31mb\x07\tc"), "a[31mb    c"); }
    #[test] fn mai_oltre_il_bordo() {
        let t = "# Titolo lungo assai\ntesto con **grassetto** e `codice` 日本語日本語\n- voce lunga lunga lunga\n1. numero\n```rust\nfn main() { println!(\"ciao mondo\"); }\n```\n| a | b |\n|--|--|\n| uno molto lungo | due molto lungo |\n> cita qualcosa di lungo";
        for l in 24..90 { for x in markdown(t, l, A) { assert!(x.width() <= l, "{l}: {x:?}"); } }
        for k in 0..t.chars().count() { markdown(&t.chars().take(k).collect::<String>(), 30, A); } // half-written text, as while it arrives
    }
    #[test] fn codice_nel_grassetto() { assert_eq!(piano(markdown("a **fa `x`:** b", 40, A)), ["  a fa x: b"]); }
    #[test] fn blocco_non_chiuso() { let v = piano(markdown("```py\nx = 1", 40, A)); assert!(v.iter().any(|r| r.contains("x = 1"))); }
}
