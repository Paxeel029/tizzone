//! Everything you see. The conversation on top, then the fuse (the context burning away), the input box, a status line.
use super::fuoco::{calore, colore, mescola, CENERE};
use super::testo::{a_capo, accorcia, grigio, largo, markdown, pulisci};
use super::copia::Vista;
use super::{comandi, App, Blocco, Modo, Tipo};
use crate::lingua::due;
use crate::modelli::{livello, Rgb, MODELLI};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};
use ratatui::Frame;
use serde_json::Value;
use unicode_width::UnicodeWidthChar;

const CHIARO: Rgb = (236, 231, 220);
const TOLTO: Rgb = (212, 122, 108);
const MESSO: Rgb = (152, 176, 118);

fn st(c: Rgb) -> Style { Style::new().fg(colore(c)) }
fn grasso(c: Rgb) -> Style { st(c).add_modifier(Modifier::BOLD) }
fn v(n: usize) -> Span<'static> { Span::raw(" ".repeat(n)) }

pub fn migliaia(n: u64) -> String { let s = n.to_string(); let mut o = String::new(); for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(if crate::lingua::italiano() { '.' } else { ',' }); } o.push(c); } o }
pub fn secondi(s: f64) -> String { if s < 10.0 { let t = format!("{s:.1} s"); if crate::lingua::italiano() { t.replace('.', ",") } else { t } } else if s < 90.0 { format!("{s:.0} s") } else { format!("{} min {:02} s", s as u64 / 60, s as u64 % 60) } }
pub fn verbo(n: &str) -> &'static str { match n { "read" => tr!("legge", "reads"), "write" => tr!("scrive il file", "writes the file"), "edit" => tr!("modifica", "edits"), "search" => tr!("cerca", "searches"), "run" => tr!("esegue", "runs"), "mcp" => tr!("chiede a", "asks"), _ => tr!("usa uno strumento", "uses a tool") } }

fn casa(p: &std::path::Path) -> String {
    let s = p.display().to_string();
    match std::env::var("HOME") { Ok(h) if !h.is_empty() && (s == h || s.starts_with(&format!("{h}/"))) => format!("~{}", &s[h.len()..]), _ => s }
}

/// The first `max` lines with a mark in front, then how many are left.
fn estratto(t: &str, max: usize, l: usize, segno: &str, c: Rgb, o: &mut Vec<Line<'static>>) {
    let t = pulisci(t.trim_end_matches('\n'));
    let r: Vec<&str> = t.split('\n').collect();
    let max = if r.len() == max + 1 { max + 1 } else { max }; // never "one more line": just show it
    for x in r.iter().take(max) { o.push(Line::from(vec![v(4), Span::styled(format!("{segno}{}", accorcia(x, l.saturating_sub(5 + largo(segno)))), st(c))])); }
    if r.len() > max { o.push(Line::from(vec![v(4), Span::styled(tr!("… altre {} righe", "… {} more lines", r.len() - max), grigio())])); }
}

/// Only the lines that really change: equal ones at the top and bottom are dropped.
fn differenza(a: &str, b: &str) -> (String, String) {
    let (x, y): (Vec<&str>, Vec<&str>) = (a.trim_matches('\n').split('\n').collect(), b.trim_matches('\n').split('\n').collect());
    let p = x.iter().zip(&y).take_while(|(m, n)| m == n).count();
    let q = x[p..].iter().rev().zip(y[p..].iter().rev()).take_while(|(m, n)| m == n).count();
    (x[p..x.len() - q].join("\n"), y[p..y.len() - q].join("\n"))
}

fn strumento(nome: &str, a: &Value, esito: &Option<String>, l: usize, aperto: bool, acc: Rgb) -> Vec<Line<'static>> {
    let g = |k: &str| a[k].as_str().unwrap_or("").to_string();
    let cosa = match nome { "read" | "write" | "edit" => g("path"), "search" => format!("«{}»{}", g("text"), if g("path").is_empty() || g("path") == "." { String::new() } else { format!(" in {}", g("path")) }), "run" => g("cmd"), "mcp" => { let x = &a["args"]; let x = if let Some(c) = x["code"].as_str() { c.to_string() } else if x.as_object().is_some_and(|o| o.is_empty()) || x.is_null() { String::new() } else { x.to_string() }; format!("{} {} {x}", g("server"), g("tool")) } _ => a.to_string() };
    let sbaglio = esito.as_ref().is_some_and(|e| e.starts_with("error"));
    let codice_uscita = esito.as_ref().filter(|_| nome == "run").and_then(|e| e.strip_prefix("exit ")?.lines().next()?.trim().parse::<i32>().ok());
    let male = sbaglio || codice_uscita.is_some_and(|c| c != 0);
    let segno = if male { ("✕", TOLTO) } else if esito.is_none() { ("◌", acc) } else { ("◆", mescola(acc, (30, 28, 25), 0.25)) };
    let testa = [v(2), Span::styled(format!("{} ", segno.0), st(segno.1)), Span::styled(format!("{} ", if nome == "write" { tr!("scrive", "writes") } else { verbo(nome) }), grigio())];
    let cosa = pulisci(&cosa); let una = cosa.replace('\n', " ⏎ ");
    let mut o = if nome == "run" && aperto { a_capo(&vec![(una, st(CHIARO))], l, &testa, &[v(4)], false) }
        else { let n = testa.iter().map(|s| largo(&s.content)).sum::<usize>(); let mut t = testa.to_vec(); t.push(Span::styled(accorcia(&una, l.saturating_sub(n + 1)), st(CHIARO))); vec![Line::from(t)] };
    let Some(e) = esito else { // not run yet: you already see what it wants to do
        match nome { "write" => estratto(&g("content"), if aperto { 400 } else { 14 }, l, "+ ", MESSO, &mut o), "edit" => { let (via, su) = differenza(&g("old"), &g("new")); if !via.is_empty() { estratto(&via, 14, l, "- ", TOLTO, &mut o); } if !su.is_empty() { estratto(&su, 14, l, "+ ", MESSO, &mut o); } } _ => {} }
        return o;
    };
    if let Some(p) = e.strip_prefix("error: the user refused this action") { let p = p.trim_start_matches([':', ' ']); estratto(&if p.is_empty() || p.starts_with('.') { tr!("non l'hai voluto", "you said no").to_string() } else { tr!("non l'hai voluto: {p}", "you said no: {p}",) }, 3, l, "", TOLTO, &mut o); return o; }
    if sbaglio { estratto(e, if aperto { 60 } else { 3 }, l, "", TOLTO, &mut o); return o; }
    let n = |chiuso: usize| if aperto { 400 } else { chiuso };
    match nome {
        "read" => if aperto { estratto(e, 400, l, "", CENERE, &mut o) } else { let k = e.lines().count(); o[0].spans.push(Span::styled(format!("  {} {}", migliaia(k as u64), if k == 1 { tr!("riga", "line") } else { tr!("righe", "lines") }), grigio())); if o[0].width() > l { o[0].spans.pop(); } },
        "write" => estratto(&g("content"), n(8), l, "+ ", MESSO, &mut o),
        "edit" => { let (via, su) = differenza(&g("old"), &g("new")); if !via.is_empty() { estratto(&via, n(8), l, "- ", TOLTO, &mut o); } if !su.is_empty() { estratto(&su, n(8), l, "+ ", MESSO, &mut o); } }
        _ => {
            let corpo = if nome == "run" { e.split_once('\n').map(|x| x.1).unwrap_or("") } else { e };
            if !corpo.trim().is_empty() { estratto(corpo, n(8), l, "", CENERE, &mut o); }
            if let Some(c) = codice_uscita.filter(|c| *c != 0) { o.push(Line::from(vec![v(4), Span::styled(tr!("uscita con errore {c}", "exited with error {c}",), st(TOLTO))])); }
        }
    }
    o
}

fn blocco(t: &Tipo, l: usize, aperto: bool, acc: Rgb) -> Vec<Line<'static>> {
    match t {
        Tipo::Utente(s) => pulisci(s).split('\n').enumerate().flat_map(|(i, r)| a_capo(&vec![(r.into(), grasso(CHIARO))], l, &[Span::styled(if i == 0 { "› " } else { "  " }, grasso(acc))], &[v(2)], false)).collect(),
        Tipo::Testo(s) => markdown(s, l, acc),
        Tipo::Nota(s) => markdown(s, l, acc).into_iter().map(|mut r| { for s in &mut r.spans { if s.style.fg.is_none() { s.style = s.style.patch(grigio()); } } r }).collect(),
        Tipo::Controllo { male, testo } => { let c = if *male { TOLTO } else { MESSO }; a_capo(&vec![(pulisci(&testo.replace('\n', " ")), st(c))], l, &[v(2), Span::styled(if *male { "✕ " } else { "✓ " }, st(c))], &[v(4)], false) }
        Tipo::Errore(s) => pulisci(s).split('\n').enumerate().flat_map(|(i, r)| a_capo(&vec![(r.into(), st(TOLTO))], l, &[Span::styled(if i == 0 { "✕ " } else { "  " }, st(TOLTO))], &[v(2)], false)).collect(),
        Tipo::Stat(s) => vec![Line::from(vec![v(2), Span::styled(accorcia(s, l.saturating_sub(3)), grigio())])],
        Tipo::Pensiero { testo, secs, .. } => {
            let c = grigio().add_modifier(Modifier::ITALIC);
            let t = pulisci(testo.trim());
            let corpo = || t.split('\n').flat_map(|r| a_capo(&vec![(r.into(), c)], l, &[v(4)], &[v(4)], false)).collect::<Vec<_>>();
            let mut o = vec![];
            if let Some(s) = secs { o.push(Line::from(vec![v(2), Span::styled(tr!("◇ ha pensato {}", "◇ thought for {}", secondi(*s)), grigio())])); if aperto { o.extend(corpo()); } }
            else { o.push(Line::from(vec![v(2), Span::styled(tr!("◇ pensa", "◇ thinking"), grigio())])); let b = corpo(); let k = if aperto { 0 } else { b.len().saturating_sub(4) }; o.extend(b.into_iter().skip(k)); }
            o
        }
        Tipo::Strumento { nome, args, esito } => strumento(nome, args, esito, l, aperto, acc),
    }
}

fn righe(b: &mut Blocco, l: usize, aperto: bool, acc: Rgb) -> &[Line<'static>] {
    if !b.cache.as_ref().is_some_and(|c| (c.0, c.1, c.2) == (l, aperto, acc)) { b.cache = Some((l, aperto, acc, blocco(&b.tipo, l, aperto, acc))); }
    &b.cache.as_ref().unwrap().3
}

/// How much it burns: embers when off, growing while starting, full when ready.
fn forza(a: &App) -> f32 {
    if let Some(c) = &a.carico { return 0.08 + 0.75 * avanzamento(c.da.elapsed().as_secs_f64(), MODELLI[c.i].attesa); }
    if a.acceso.is_some() { 0.86 } else { 0.0 }
}
fn avanzamento(s: f64, attesa: u32) -> f32 { let t = if attesa > 0 { attesa as f64 } else { 30.0 }; (if s < t * 0.9 { s / t } else { 0.9 + 0.1 * (1.0 - (-(s - t * 0.9) / t).exp()) }) as f32 }

fn benvenuto(f: &mut Frame, a: &mut App, r: Rect) {
    let acc = a.tinta();
    let brucia = a.acceso.is_some() || a.carico.is_some();
    a.fuoco.passo(forza(a));
    let fiamma = a.fuoco.righe(if brucia { acc } else { mescola(CENERE, (190, 96, 60), 0.35) });
    let lf = a.fuoco.l as u16;
    let mut t = vec![Line::from(Span::styled("tizzone", grasso(if brucia { acc } else { CHIARO }))), Line::default()];
    match (&a.carico, a.acceso) {
        (Some(c), _) => t.push(Line::from(tr!("{} si accende", "{} is starting", MODELLI[c.i].nome))),
        (_, Some(i)) => { let m = &MODELLI[i]; t.push(Line::from(vec![Span::raw(m.nome), Span::styled(tr!("  brucia come il {}", "  burns like {}", due(m.elemento)), grigio())])); }
        _ => t.push(Line::from(if a.cerco { tr!("guardo se c'è un modello acceso", "looking for a running model") } else if a.spengo { tr!("si spegne", "stopping") } else { tr!("nessun modello acceso", "no model running") })),
    }
    t.push(Line::from(Span::raw(casa(&a.dir))));
    t.push(Line::from(Span::styled(a.modo.spiega(), grigio())));
    t.push(Line::default());
    t.push(Line::from(vec![Span::styled("/", st(acc)), Span::styled(tr!(" comandi    ", " commands    "), grigio()), Span::styled(tr!("Maiusc+Tab", "Shift+Tab"), st(acc)), Span::styled(tr!(" cambia modo", " changes mode"), grigio())]));
    let largo_ok = r.width >= lf + 44;
    let h = if largo_ok { 8 } else { t.len() as u16 };
    if r.height < h { let n = t.len(); f.render_widget(Paragraph::new(t.into_iter().take(r.height as usize).collect::<Vec<_>>()), Rect { x: r.x + 2, width: r.width.saturating_sub(2), height: (n as u16).min(r.height), ..r }); return; }
    let y = r.y + (r.height - h) * 2 / 5;
    if largo_ok {
        f.render_widget(Paragraph::new(fiamma), Rect { x: r.x + 1, y, width: lf, height: 8 });
        f.render_widget(Paragraph::new(t), Rect { x: r.x + lf + 4, y: y + 1, width: r.width - lf - 4, height: 7 });
    } else { f.render_widget(Paragraph::new(t), Rect { x: r.x + 2, y, width: r.width - 2, height: h }); }
}

/// All the lines of the conversation, even those off screen.
pub fn tutte(a: &mut App, l: usize) -> Vec<Line<'static>> {
    let acc = a.attivo().map(|i| MODELLI[i].colore).unwrap_or(CENERE);
    let aperto = a.aperto;
    let mut o: Vec<Line<'static>> = vec![];
    let mut prima = 0u8; // 1 = tool or statistics: steps stay close together
    for b in &mut a.blocchi {
        if !aperto && matches!(b.tipo, Tipo::Pensiero { secs: Some(s), .. } if s < 1.0) { continue; } // an instant is not news
        let k = match b.tipo { Tipo::Strumento { .. } | Tipo::Controllo { .. } => 1, Tipo::Pensiero { secs: Some(_), .. } if !aperto => 1, _ => 2 };
        if !o.is_empty() && !(prima == 1 && k == 1 && !aperto) { o.push(Line::default()); }
        o.extend_from_slice(righe(b, l, aperto, acc)); prima = k;
    }
    o
}

fn conversazione(f: &mut Frame, a: &mut App, r: Rect) {
    let acc = a.attivo().map(|i| MODELLI[i].colore).unwrap_or(CENERE);
    let l = (r.width as usize).saturating_sub(2).min(118);
    let o = tutte(a, l);
    let r = Rect { height: r.height.saturating_sub(1).max(1), ..r }; // a line of air above the fuse
    let (n, h) = (o.len(), r.height as usize);
    // while selecting, the text stays still even if the model writes; afterwards the highlight goes away as soon as more arrives
    if let Some(s) = &a.sel { if s.giu { if let Some(v) = a.vista { a.scorri += n.saturating_sub(v.n); } } else if s.blocchi != a.blocchi.len() || a.vista.is_some_and(|v| v.l != l) { a.sel = None; } }
    a.scorri = a.scorri.min(n.saturating_sub(h));
    let da = n.saturating_sub(h + a.scorri);
    a.vista = Some(Vista { r, n, l });
    let largo_riga: Vec<usize> = o.iter().skip(da).take(h).map(Line::width).collect();
    f.render_widget(Paragraph::new(o.into_iter().skip(da).take(h).collect::<Vec<_>>()), r);
    if let Some(s) = a.sel.as_ref().filter(|s| s.mosso) {
        let (p, q) = s.ordine(); let sfondo = colore(mescola(acc, (20, 19, 17), 0.68));
        for (k, w) in largo_riga.iter().enumerate() {
            let i = da + k; if i < p.0 || i > q.0 { continue; }
            for x in (if i == p.0 { p.1 } else { 0 })..(if i == q.0 { q.1 + 1 } else { *w }).min(*w).min(r.width as usize) { f.buffer_mut()[(r.x + x as u16, r.y + k as u16)].set_bg(sfondo); }
        }
    }
    if a.scorri > 0 && r.width > 30 {
        let s = tr!(" ↓ altre {} righe, Esc per tornare in fondo ", " ↓ {} more lines, Esc for the bottom ", a.scorri); let w = largo(&s) as u16;
        if w < r.width { let z = Rect { x: r.x + r.width - w, y: r.y + r.height - 1, width: w, height: 1 }; f.render_widget(Clear, z); f.render_widget(Paragraph::new(Span::styled(s, st(acc))), z); }
    }
}

/// Small ember next to the status: the faster the model, the taller and brighter.
fn brace(a: &mut App, acc: Rgb, forza: f32) -> Vec<Span<'static>> {
    const G: [&str; 7] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇"];
    (0..4).map(|i| { let k = (forza * (0.45 + 0.75 * a.dado.f()) * if i == 0 || i == 3 { 0.6 } else { 1.0 }).clamp(0.0, 1.0); Span::styled(G[(k * 6.0) as usize], st(calore(acc, 0.25 + 0.75 * k))) }).collect()
}

fn stato(a: &mut App, l: usize) -> Option<Line<'static>> {
    let acc = a.tinta();
    let (cosa, coda, forza) = if let Some(w) = &a.lavoro {
        let vel = a.velocita();
        let mut c = format!(" · {}", secondi(w.da.elapsed().as_secs_f64()));
        if let Some(x) = vel { c.push_str(&format!(" · {x:.0} tok/s")); }
        (if a.obiettivo.is_some() { tr!("obiettivo · {}", "goal · {}", w.stato) } else { w.stato.clone() }, c + tr!(" · Esc ferma", " · Esc stops"), (vel.unwrap_or(40.0) as f32 / 230.0).clamp(0.15, 1.0))
    } else if let Some(c) = &a.carico {
        let (m, s) = (&MODELLI[c.i], c.da.elapsed().as_secs_f64());
        (tr!("accende {}", "starting {}", m.nome), tr!(" · {}{} · Esc annulla", " · {}{} · Esc cancels", secondi(s.floor()).replace(",0", ""), if m.attesa > 0 { tr!(" di circa {}", " of about {}", m.attesa) } else { String::new() }), avanzamento(s, m.attesa))
    } else if a.spengo { (tr!("spegne il modello", "stopping the model").into(), String::new(), 0.1) } else { return None };
    let mut o = vec![v(2)]; o.extend(brace(a, acc, forza)); o.push(v(1));
    o.push(Span::styled(accorcia(&cosa, l.saturating_sub(8)), st(CHIARO)));
    let resto = l.saturating_sub(o.iter().map(|s| largo(&s.content)).sum()); if resto > 4 { o.push(Span::styled(accorcia(&coda, resto), grigio())); }
    Some(Line::from(o))
}

/// The fuse: the burnt part is the context used (while a model starts, the time elapsed).
fn miccia(a: &mut App, l: usize) -> Line<'static> {
    let acc = a.tinta();
    let (q, vivo) = if let Some(c) = &a.carico { (avanzamento(c.da.elapsed().as_secs_f64(), MODELLI[c.i].attesa), true) } else { (a.usati as f32 / a.ctx() as f32, a.lavoro.is_some()) };
    if a.attivo().is_none() { return Line::from(Span::styled("─".repeat(l), st(mescola(CENERE, (20, 19, 17), 0.55)))); }
    let p = ((q.clamp(0.0, 1.0) * l as f32) as usize).min(l.saturating_sub(1));
    let scura = mescola(acc, (20, 19, 17), 0.5);
    let mut o = vec![Span::styled("╌".repeat(p), st(mescola(CENERE, (20, 19, 17), 0.45)))];
    let caldo = if vivo { 0.65 + 0.35 * a.dado.f() } else { 0.55 };
    o.push(Span::styled(if vivo && a.dado.f() < 0.3 { "✧" } else { "✦" }, st(calore(acc, caldo))));
    for i in 0..6.min(l.saturating_sub(p + 1)) { o.push(Span::styled("─", st(mescola(calore(acc, caldo), scura, (i + 1) as f32 / 6.0)))); }
    o.push(Span::styled("─".repeat(l.saturating_sub(p + 7)), st(scura)));
    Line::from(o)
}

/// The text of the input box split into screen lines, with the cursor position.
fn casella(s: &[char], cur: usize, l: usize) -> (Vec<String>, usize, usize) {
    let (mut o, mut x, mut c) = (vec![String::new()], 0, (0, 0));
    for (i, ch) in s.iter().enumerate() {
        let w = ch.width().unwrap_or(0);
        if *ch != '\n' && x + w > l { o.push(String::new()); x = 0; }
        if i == cur { c = (o.len() - 1, x); }
        if *ch == '\n' { o.push(String::new()); x = 0; } else { o.last_mut().unwrap().push(*ch); x += w; }
    }
    if cur >= s.len() { if x >= l { o.push(String::new()); x = 0; } c = (o.len() - 1, x); }
    (o, c.0, c.1)
}

fn selettore(a: &App, l: usize, h: usize) -> Vec<Line<'static>> {
    let s = a.scelta.as_ref().unwrap();
    let mut o = vec![Line::from(vec![v(2), Span::styled(tr!("Quale modello accendo?", "Start the model?"), grasso(CHIARO)), Span::styled(a.avviso.as_ref().map(|x| format!("  {}", accorcia(&x.0, l.saturating_sub(28)))).unwrap_or_default(), st(a.tinta()))]), Line::default()];
    let posti = h.saturating_sub(5).max(1);
    let da = s.riga.saturating_sub(posti.saturating_sub(1));
    for (i, m) in MODELLI.iter().enumerate().skip(da).take(posti) {
        let q = i == s.riga; let acceso = a.acceso == Some(i);
        let mut r = vec![Span::styled(if q { "› " } else { "  " }, grasso(m.colore)), Span::styled(if acceso { "● " } else { "○ " }, st(if acceso || q { m.colore } else { CENERE })),
            Span::styled(format!("{:<16}", m.nome), if q { grasso(m.colore) } else { st(CHIARO) })];
        let resto = l.saturating_sub(r.iter().map(|s| largo(&s.content)).sum::<usize>() + 3);
        if resto > 8 { r.push(Span::styled(format!("  {}", accorcia(due(m.nota), resto)), grigio())); }
        o.push(Line::from(r));
    }
    if da + posti > MODELLI.len() { let q = s.riga == MODELLI.len(); o.push(Line::from(vec![Span::styled(if q { "› " } else { "  " }, grasso(CHIARO)), Span::styled(tr!("  Spento          ", "  Off             "), if q { grasso(CHIARO) } else { st(CHIARO) }), Span::styled(tr!("libera la scheda video", "frees the graphics card"), grigio())])); }
    o.push(Line::default());
    let mut p = vec![v(2)];
    if let Some(m) = MODELLI.get(s.riga) {
        p.push(Span::styled(tr!("ragiona ", "reasoning "), grigio()));
        for (i, x) in m.livelli.iter().enumerate() { p.push(Span::styled(format!(" {} ", livello(x)), if i == s.pensa { Style::new().fg(colore((20, 19, 17))).bg(colore(m.colore)).add_modifier(Modifier::BOLD) } else { grigio() })); }
        if l >= 76 { p.push(Span::styled(tr!("   ←→ cambia   ", "   ←→ change   "), grigio())); } else { p.push(v(2)); }
    }
    if l >= 60 { p.push(Span::styled(if s.riga == MODELLI.len() { tr!("Invio spegne   Esc chiude", "Enter stops it   Esc closes") } else if a.acceso == Some(s.riga) { tr!("Invio conferma   Esc chiude", "Enter confirms   Esc closes") } else { tr!("Invio accende   Esc chiude", "Enter starts it   Esc closes") }, grigio())); }
    o.push(Line::from(p));
    o
}

fn riprendi(a: &App, l: usize, h: usize) -> Vec<Line<'static>> {
    let e = a.elenco.as_ref().unwrap(); let posti = h.saturating_sub(2).max(1); let da = (e.riga + 1).saturating_sub(posti);
    let mut o = vec![Line::from(vec![v(2), Span::styled(tr!("Quale conversazione riapro?", "Which conversation?"), grasso(CHIARO)), Span::styled(tr!("   Invio riapre   Esc chiude", "   Enter opens   Esc closes"), grigio())]), Line::default()];
    for (i, x) in e.voci.iter().enumerate().skip(da).take(posti) { let q = i == e.riga; o.push(Line::from(vec![Span::styled(if q { "› " } else { "  " }, grasso(a.tinta())), Span::styled(accorcia(&pulisci(&x.titolo), l.saturating_sub(18)), if q { grasso(CHIARO) } else { st(CHIARO) }), Span::styled(format!("  {}", x.quando), grigio())])); }
    o
}

fn piede(a: &App, l: usize) -> Line<'static> {
    let acc = a.tinta();
    let destra = match a.attivo() { Some(i) => { let m = &MODELLI[i]; let q = if m.livelli.contains(&a.pensa.as_str()) { a.pensa.as_str() } else { m.livelli[0] }; format!("{} · {}", m.nome, if q == "none" { tr!("non ragiona", "no reasoning").into() } else { tr!("ragiona {}", "reasoning {}", livello(q)) }) } None => if a.cerco { String::new() } else { tr!("nessun modello acceso", "no model running").into() } };
    let modo = a.modo.nome();
    if let Some(i) = a.istruisce { return Line::from(vec![v(2), Span::styled(accorcia(&tr!("istruzioni per {} · Invio salva · Alt+Invio a capo · Esc annulla", "instructions for {} · Enter saves · Alt+Enter new line · Esc cancels", MODELLI[i].nome), l.saturating_sub(3)), st(acc))]); }
    if let Some((s, _)) = &a.avviso { return Line::from(vec![v(2), Span::styled(accorcia(s, l.saturating_sub(3)), st(acc))]); }
    let q = a.usati as f64 / a.ctx() as f64;
    let mut sx = vec![v(2), Span::styled(modo, grasso(if a.modo != Modo::Chat { acc } else { CHIARO }))];
    let extra = format!("{}{}", if a.rete { tr!(" · rete", " · net") } else { "" }, if a.accesi.is_empty() { String::new() } else { format!(" · {}", a.accesi.join(", ")) });
    let ctx = if a.usati > 0 { tr!("{extra} · contesto {:.0}%", "{extra} · context {:.0}%", q * 100.0) } else { extra };
    let posto = l.saturating_sub(2 + modo.len() + largo(&ctx) + 3 + largo(&destra) + 4);
    if posto > 8 { sx.push(Span::styled(format!(" · {}", accorcia(&casa(&a.dir), posto)), grigio())); }
    sx.push(Span::styled(ctx, grigio()));
    let n: usize = sx.iter().map(|s| largo(&s.content)).sum();
    if n + largo(&destra) + 3 < l { sx.push(v(l - n - largo(&destra) - 2)); sx.push(Span::styled(destra, grigio())); }
    Line::from(sx)
}

pub fn tutto(f: &mut Frame, a: &mut App) {
    if a.blocchi.is_empty() { a.vista = None; a.sel = None; }
    let z = f.area(); let l = z.width as usize;
    if z.width < 20 || z.height < 6 { f.render_widget(Paragraph::new(tr!("finestra troppo piccola", "window too small")), z); return; }
    let vivo = stato(a, l); let m = miccia(a, l);
    if a.scelta.is_some() {
        let h = (MODELLI.len() as u16 + 6).min(z.height - 2);
        let y = z.y + z.height - h;
        alto(f, a, Rect { height: z.height - h - 1, ..z });
        f.render_widget(Paragraph::new(m), Rect { y: y - 1, height: 1, ..z });
        f.render_widget(Paragraph::new(selettore(a, l, h as usize)), Rect { y, height: h, ..z });
        return;
    }
    if let Some(n) = a.mcp.as_ref().map(|x| x.1.len()) {
        let h = (n as u16 + 5).min(z.height - 2); let y = z.y + z.height - h;
        alto(f, a, Rect { height: z.height - h - 1, ..z });
        f.render_widget(Paragraph::new(m), Rect { y: y - 1, height: 1, ..z });
        let (q, v) = a.mcp.as_ref().map(|x| (x.0, &x.1)).unwrap(); let acc = a.tinta();
        let mut o = vec![Line::from(vec![Span::raw("  "), Span::styled(tr!("Quali programmi collego?", "Which programs should I connect?"), grasso(CHIARO)), Span::styled(tr!("   Invio accende o spegne   Esc chiude", "   Enter turns on or off   Esc closes"), grigio())]), Line::default()];
        for (i, x) in v.iter().enumerate() { o.push(Line::from(vec![Span::styled(if i == q { "› " } else { "  " }, grasso(acc)), Span::styled(if x.acceso { "● " } else { "○ " }, st(if x.acceso { acc } else { CENERE })), Span::styled(format!("{:<14}", accorcia(&x.nome, 13)), if i == q { grasso(CHIARO) } else { st(CHIARO) }), Span::styled(accorcia(&format!("{}{}", x.cosa, if x.pronto { tr!(", collegato", ", connected") } else if x.acceso { tr!(", parte al prossimo messaggio", ", starts with the next message") } else { "" }), l.saturating_sub(20)), grigio())])); }
        o.push(Line::default()); o.push(Line::from(vec![Span::raw("  "), Span::styled(accorcia(tr!("ognuno acceso occupa un po' di contesto: tieni solo quello che serve", "each one takes some context: keep only what you need"), l.saturating_sub(3)), grigio())]));
        f.render_widget(Paragraph::new(o), Rect { y, height: h, ..z });
        return;
    }
    if let Some(e) = &a.elenco {
        let h = (e.voci.len() as u16 + 2).min(z.height / 2).max(3).min(z.height - 2); let y = z.y + z.height - h;
        alto(f, a, Rect { height: z.height - h - 1, ..z });
        f.render_widget(Paragraph::new(m), Rect { y: y - 1, height: 1, ..z });
        f.render_widget(Paragraph::new(riprendi(a, l, h as usize)), Rect { y, height: h, ..z });
        return;
    }
    let (r, cy, cx) = casella(&a.scritto, a.cur, l.saturating_sub(4).max(1));
    let hc = (r.len() as u16).min((z.height / 3).max(1)); let salta = (cy as u16 + 1).saturating_sub(hc);
    let p = a.proposte(); let hp = if p.is_empty() { 1 } else { (p.len() as u16).min(z.height.saturating_sub(hc + 4)).max(1) };
    let hs = vivo.is_some() as u16;
    let sotto = hs + 1 + hc + 1 + hp;
    if z.height <= sotto { f.render_widget(Paragraph::new(tr!("finestra troppo piccola", "window too small")), z); return; }
    alto(f, a, Rect { height: z.height - sotto, ..z });
    let mut y = z.y + z.height - sotto;
    if let Some(s) = vivo { f.render_widget(Paragraph::new(s), Rect { y, height: 1, ..z }); y += 1; }
    f.render_widget(Paragraph::new(m), Rect { y, height: 1, ..z }); y += 1;
    let acc = a.tinta();
    f.render_widget(Paragraph::new(Span::styled("›", grasso(acc))), Rect { x: z.x, y, width: 1, height: 1 });
    let testo: Vec<Line> = if let Some(d) = a.chiede.as_ref().filter(|d| !d.perche) {
        vec![Line::from(vec![Span::styled(match d.call.name.as_str() { "run" => tr!("Lo eseguo?  ", "Run it?  "), "write" => tr!("Scrivo questo file?  ", "Write this file?  "), "edit" => tr!("Faccio questa modifica?  ", "Make this edit?  "), _ => tr!("Uso questo programma?  ", "Use this program?  ") }, grasso(CHIARO)), Span::styled(tr!("Invio", "Enter"), grasso(acc)), Span::styled(tr!(" sì   ", " yes   "), grigio()), Span::styled("A", grasso(acc)), Span::styled(tr!(" sì a tutto   ", " yes to all   "), grigio()), Span::styled("N", grasso(acc)), Span::styled(" no   ", grigio()), Span::styled("Esc", grasso(acc)), Span::styled(tr!(" ferma", " stop"), grigio())])]
    } else if a.scritto.is_empty() { vec![Line::from(Span::styled(if a.chiede.is_some() { tr!("Cosa deve fare invece? (Invio manda, anche vuoto)", "What should it do instead? (Enter sends, even empty)") } else if a.istruisce.is_some() { tr!("Tono, ruolo, regole: poche righe chiare", "Tone, role, rules: a few clear lines") } else if a.lavoro.is_some() { if a.modo == Modo::Chat { "" } else { tr!("Scrivi per guidarlo mentre lavora", "Type to steer it while it works") } } else if a.modo != Modo::Chat { tr!("Cosa devo fare in questa cartella?", "What should I do in this folder?") } else { tr!("Scrivi un messaggio", "Type a message") }, grigio()))] } else { r.iter().skip(salta as usize).take(hc as usize).map(|s| Line::from(Span::raw(s.clone()))).collect() };
    f.render_widget(Paragraph::new(testo), Rect { x: z.x + 2, y, width: z.width - 2, height: hc });
    f.set_cursor_position((z.x + 2 + cx as u16, y + cy as u16 - salta)); y += hc + 1;
    if p.is_empty() { f.render_widget(Paragraph::new(piede(a, l)), Rect { y, height: 1, ..z }); return; }
    let q = a.menu.min(p.len() - 1); let da = (q + 1).saturating_sub(hp as usize);
    let w = comandi().map(|c| c.0.len()).max().unwrap() + 3;
    let voci: Vec<Line> = p.iter().enumerate().skip(da).take(hp as usize).map(|(i, c)| Line::from(vec![Span::styled(if i == q { "› " } else { "  " }, grasso(acc)), Span::styled(format!("/{:<w$}", c.0), if i == q { grasso(acc) } else { st(CHIARO) }), Span::styled(accorcia(c.1, l.saturating_sub(w + 4)), grigio())])).collect();
    f.render_widget(Paragraph::new(voci), Rect { y, height: hp, ..z });
}
fn alto(f: &mut Frame, a: &mut App, r: Rect) { if a.blocchi.is_empty() { benvenuto(f, a, r) } else { conversazione(f, a, r) } }

#[cfg(test)]
mod t {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};
    /// Every state at every window size: it must never fail.
    #[test] fn regge_ogni_finestra() {
        let mut a = App::new(std::path::PathBuf::from("/tmp"));
        a.acceso = Some(0); a.usati = 60000;
        for t in [Tipo::Utente("ciao\nmondo ".repeat(20)), Tipo::Testo("# T\n| a | b |\n|--|--|\n| 1 | 2 |\n```rs\nfn x() {}\n```".into()), Tipo::Errore("no".into()), Tipo::Stat("x".into()),
            Tipo::Strumento { nome: "edit".into(), args: serde_json::json!({"path":"a","old":"x\ny","new":"z"}), esito: Some("edited".into()) }, Tipo::Strumento { nome: "run".into(), args: serde_json::json!({"cmd":"ls"}), esito: Some("exit 1\nboh".into()) }] { a.blocchi.push(Blocco { tipo: t, cache: None }); }
        for pieno in [true, false] { if !pieno { a.blocchi.clear(); }
            for scelta in [None, Some(0), Some(MODELLI.len())] { a.scelta = scelta.map(|riga| super::super::Scelta { riga, pensa: 0 });
                for testo in ["", "/", "una riga\nun'altra 日本 lunga lunga lunga lunga lunga lunga"] { a.scritto = testo.chars().collect(); a.cur = a.scritto.len();
                    for w in (1..140).step_by(7) { for h in 1..45 { a.scorri = 5; Terminal::new(TestBackend::new(w, h)).unwrap().draw(|f| tutto(f, &mut a)).unwrap(); } } } } }
    }
    #[test] fn solo_quello_che_cambia() { assert_eq!(differenza("a\nb\nc", "a\nx\ny\nc"), ("b".into(), "x\ny".into())); assert_eq!(differenza("a", "a\nb"), ("".into(), "b".into())); assert_eq!(differenza("a\na", "a"), ("a".into(), "".into())); }
    #[test] fn numeri() { assert_eq!(migliaia(1234567), tr!("1.234.567", "1,234,567")); assert_eq!(secondi(4.23), tr!("4,2 s", "4.2 s")); assert_eq!(secondi(125.0), "2 min 05 s"); }
}
