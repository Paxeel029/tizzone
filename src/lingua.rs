//! Two languages, one source: `tr!("italiano", "english")`, with arguments as in `format!`.
pub fn italiano() -> bool {
    static I: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *I.get_or_init(|| ["TIZZONE_LANG", "LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).is_some_and(|v| v.starts_with("it")))
}
#[macro_export]
macro_rules! tr {
    ($i:literal, $e:literal) => { if $crate::lingua::italiano() { $i } else { $e } };
    ($i:literal, $e:literal, $($a:tt)*) => { if $crate::lingua::italiano() { format!($i, $($a)*) } else { format!($e, $($a)*) } };
}
/// For text that is already in both languages.
pub fn due(p: (&'static str, &'static str)) -> &'static str { if italiano() { p.0 } else { p.1 } }
