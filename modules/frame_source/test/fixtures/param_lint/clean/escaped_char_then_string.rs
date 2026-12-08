// Clean: an escaped char literal followed by a string that contains
// ".default(" must not be reported.
pub fn quotes() -> ([char; 2], &'static str) {
    let q = ['\'','"']; let s = ".default(1) belongs in the param file";
    (q, s)
}
