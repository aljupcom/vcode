//! Pure-Rust Arabic contextual letter shaping (Presentation Forms-B) and
//! lightweight BiDi visual reordering for `egui`.

/// Shape Arabic letters into their contextual Unicode Presentation Forms-B
/// and reorder RTL runs for visual LTR display inside `egui`.
pub fn shape_for_display(text: &str) -> String {
    if !contains_arabic(text) {
        return text.to_owned();
    }
    text.lines()
        .map(shape_line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Shape Arabic letters 1-to-1 (preserving exact character count without merging
/// Lam-Alef ligatures or stripping diacritics) so `egui::TextEdit` layouters
/// can render connected, right-to-left Arabic live while typing without cursor panic.
pub fn shape_for_input_1to1(text: &str) -> String {
    if !contains_arabic(text) {
        return text.to_owned();
    }
    text.split('\n')
        .map(shape_line_1to1)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Shape Arabic comments/strings inside a line of source code WITHOUT reversing
/// the LTR code structure (e.g. `$msg = "مرحبا"; // تعليق`).
pub fn shape_code_preserving_ltr(code: &str) -> String {
    if !contains_arabic(code) {
        return code.to_owned();
    }
    code.split('\n')
        .map(|line| {
            if !contains_arabic(line) {
                return line.to_owned();
            }
            let mut out = String::with_capacity(line.len() * 2);
            let chars: Vec<char> = line.chars().collect();
            let mut i = 0;
            while i < chars.len() {
                if is_arabic_char(chars[i]) {
                    let start = i;
                    while i < chars.len()
                        && (is_arabic_char(chars[i])
                            || is_diacritic(chars[i])
                            || (chars[i] == ' '
                                && i + 1 < chars.len()
                                && is_arabic_char(chars[i + 1])))
                    {
                        i += 1;
                    }
                    let slice: String = chars[start..i].iter().collect();
                    let shaped = shape_arabic_chars(&slice);
                    for ch in shaped.chars().rev() {
                        out.push(ch);
                    }
                } else {
                    out.push(chars[i]);
                    i += 1;
                }
            }
            out
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Strictly 1-to-1 Arabic contextual shaping + RTL phrase ordering for live code
/// inside `egui::TextEdit`. Preserves exact character count (`out.chars().count()
/// == span.chars().count()`) and leaves all surrounding LTR source code untouched
/// so cursor movement, selection, copy/paste, and syntax highlighting never drift.
pub fn shape_code_span_1to1(span: &str) -> String {
    if !contains_arabic(span) {
        return span.to_owned();
    }
    let chars: Vec<char> = span.chars().collect();
    let mut out = String::with_capacity(span.len() * 2);
    let mut i = 0;
    while i < chars.len() {
        if is_arabic_char(chars[i]) {
            let start = i;
            let mut last_arabic = i;
            let mut j = i + 1;
            while j < chars.len() {
                let c = chars[j];
                if is_arabic_char(c) {
                    last_arabic = j;
                    j += 1;
                } else if is_diacritic(c)
                    || matches!(
                        c,
                        ' ' | '،' | '؛' | '؟' | '.' | '!' | ':' | '-' | '0'..='9'
                    )
                {
                    j += 1;
                } else {
                    break;
                }
            }
            let end = last_arabic + 1;
            // Include any trailing diacritics attached to `last_arabic`
            let mut end_with_marks = end;
            while end_with_marks < chars.len() && is_diacritic(chars[end_with_marks]) {
                end_with_marks += 1;
            }
            let phrase = &chars[start..end_with_marks];
            let shaped = shape_phrase_1to1(phrase);
            // Reverse the shaped phrase for visual RTL while keeping embedded ASCII digit runs LTR
            let visual = reverse_preserving_digits(&shaped);
            for ch in visual {
                out.push(ch);
            }
            i = end_with_marks;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn shape_phrase_1to1(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    for i in 0..chars.len() {
        let c = chars[i];
        if let Some((iso, fin, init, med)) = forms(c) {
            // Find previous non-diacritic char
            let prev_connects = (0..i)
                .rev()
                .find(|&k| !is_diacritic(chars[k]))
                .map(|k| connects_left(chars[k]))
                .unwrap_or(false);
            // Find next non-diacritic char
            let next_connects = ((i + 1)..chars.len())
                .find(|&k| !is_diacritic(chars[k]))
                .map(|k| connects_right(chars[k]))
                .unwrap_or(false);
            let ch = match (prev_connects, next_connects) {
                (true, true) => med.unwrap_or(fin),
                (true, false) => fin,
                (false, true) => init.unwrap_or(iso),
                (false, false) => iso,
            };
            out.push(ch);
        } else {
            out.push(c);
        }
    }
    out
}

fn reverse_preserving_digits(chars: &[char]) -> Vec<char> {
    let mut runs: Vec<(bool, Vec<char>)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let mut digits = Vec::new();
            while i < chars.len() && chars[i].is_ascii_digit() {
                digits.push(chars[i]);
                i += 1;
            }
            runs.push((true, digits));
        } else {
            let mut rtl = Vec::new();
            while i < chars.len() && !chars[i].is_ascii_digit() {
                rtl.push(chars[i]);
                i += 1;
            }
            runs.push((false, rtl));
        }
    }
    let mut visual = Vec::with_capacity(chars.len());
    for (is_digits, run) in runs.into_iter().rev() {
        if is_digits {
            visual.extend(run);
        } else {
            visual.extend(run.into_iter().rev());
        }
    }
    visual
}

pub fn contains_arabic(text: &str) -> bool {
    text.chars().any(is_arabic_char)
}

fn is_arabic_char(c: char) -> bool {
    matches!(
        c as u32,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF
    )
}

fn is_diacritic(c: char) -> bool {
    matches!(c as u32, 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06ED)
}

fn forms(c: char) -> Option<(char, char, Option<char>, Option<char>)> {
    Some(match c {
        'ء' => ('\u{FE80}', '\u{FE80}', None, None),
        'آ' => ('\u{FE81}', '\u{FE82}', None, None),
        'أ' => ('\u{FE83}', '\u{FE84}', None, None),
        'ؤ' => ('\u{FE85}', '\u{FE86}', None, None),
        'إ' => ('\u{FE87}', '\u{FE88}', None, None),
        'ئ' => ('\u{FE89}', '\u{FE8A}', Some('\u{FE8B}'), Some('\u{FE8C}')),
        'ا' => ('\u{FE8D}', '\u{FE8E}', None, None),
        'ب' => ('\u{FE8F}', '\u{FE90}', Some('\u{FE91}'), Some('\u{FE92}')),
        'ة' => ('\u{FE93}', '\u{FE94}', None, None),
        'ت' => ('\u{FE95}', '\u{FE96}', Some('\u{FE97}'), Some('\u{FE98}')),
        'ث' => ('\u{FE99}', '\u{FE9A}', Some('\u{FE9B}'), Some('\u{FE9C}')),
        'ج' => ('\u{FE9D}', '\u{FE9E}', Some('\u{FE9F}'), Some('\u{FEA0}')),
        'ح' => ('\u{FEA1}', '\u{FEA2}', Some('\u{FEA3}'), Some('\u{FEA4}')),
        'خ' => ('\u{FEA5}', '\u{FEA6}', Some('\u{FEA7}'), Some('\u{FEA8}')),
        'د' => ('\u{FEA9}', '\u{FEAA}', None, None),
        'ذ' => ('\u{FEAB}', '\u{FEAC}', None, None),
        'ر' => ('\u{FEAD}', '\u{FEAE}', None, None),
        'ز' => ('\u{FEAF}', '\u{FEB0}', None, None),
        'س' => ('\u{FEB1}', '\u{FEB2}', Some('\u{FEB3}'), Some('\u{FEB4}')),
        'ش' => ('\u{FEB5}', '\u{FEB6}', Some('\u{FEB7}'), Some('\u{FEB8}')),
        'ص' => ('\u{FEB9}', '\u{FEBA}', Some('\u{FEBB}'), Some('\u{FEBC}')),
        'ض' => ('\u{FEBD}', '\u{FEBE}', Some('\u{FEBF}'), Some('\u{FEC0}')),
        'ط' => ('\u{FEC1}', '\u{FEC2}', Some('\u{FEC3}'), Some('\u{FEC4}')),
        'ظ' => ('\u{FEC5}', '\u{FEC6}', Some('\u{FEC7}'), Some('\u{FEC8}')),
        'ع' => ('\u{FEC9}', '\u{FECA}', Some('\u{FECB}'), Some('\u{FECC}')),
        'غ' => ('\u{FECD}', '\u{FECE}', Some('\u{FECF}'), Some('\u{FED0}')),
        'ف' => ('\u{FED1}', '\u{FED2}', Some('\u{FED3}'), Some('\u{FED4}')),
        'ق' => ('\u{FED5}', '\u{FED6}', Some('\u{FED7}'), Some('\u{FED8}')),
        'ك' => ('\u{FED9}', '\u{FEDA}', Some('\u{FEDB}'), Some('\u{FEDC}')),
        'ل' => ('\u{FEDD}', '\u{FEDE}', Some('\u{FEDF}'), Some('\u{FEE0}')),
        'م' => ('\u{FEE1}', '\u{FEE2}', Some('\u{FEE3}'), Some('\u{FEE4}')),
        'ن' => ('\u{FEE5}', '\u{FEE6}', Some('\u{FEE7}'), Some('\u{FEE8}')),
        'ه' => ('\u{FEE9}', '\u{FEEA}', Some('\u{FEEB}'), Some('\u{FEEC}')),
        'و' => ('\u{FEED}', '\u{FEEE}', None, None),
        'ى' => ('\u{FEEF}', '\u{FEF0}', None, None),
        'ي' => ('\u{FEF1}', '\u{FEF2}', Some('\u{FEF3}'), Some('\u{FEF4}')),
        'ـ' => ('\u{0640}', '\u{0640}', Some('\u{0640}'), Some('\u{0640}')),
        _ => return None,
    })
}

fn lam_alef_ligature(alef: char, prev_connects: bool) -> Option<char> {
    Some(match (alef, prev_connects) {
        ('آ', false) => '\u{FEF5}',
        ('آ', true) => '\u{FEF6}',
        ('أ', false) => '\u{FEF7}',
        ('أ', true) => '\u{FEF8}',
        ('إ', false) => '\u{FEF9}',
        ('إ', true) => '\u{FEFA}',
        ('ا', false) => '\u{FEFB}',
        ('ا', true) => '\u{FEFC}',
        _ => return None,
    })
}

fn connects_left(c: char) -> bool {
    forms(c).map(|(_, _, init, _)| init.is_some()).unwrap_or(false)
}

fn connects_right(c: char) -> bool {
    forms(c).is_some()
}

fn shape_arabic_chars(line: &str) -> String {
    let chars: Vec<char> = line.chars().filter(|c| !is_diacritic(*c)).collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        let prev_connects = i > 0 && connects_left(chars[i - 1]);

        if c == 'ل' && i + 1 < chars.len() {
            if let Some(lig) = lam_alef_ligature(chars[i + 1], prev_connects) {
                out.push(lig);
                i += 2;
                continue;
            }
        }

        if let Some((iso, fin, init, med)) = forms(c) {
            let next_connects = i + 1 < chars.len() && connects_right(chars[i + 1]);
            let shaped = match (prev_connects, next_connects) {
                (true, true) => med.unwrap_or(fin),
                (true, false) => fin,
                (false, true) => init.unwrap_or(iso),
                (false, false) => iso,
            };
            out.push(shaped);
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

fn shape_line_1to1(line: &str) -> String {
    if !contains_arabic(line) {
        return line.to_owned();
    }
    let chars: Vec<char> = line.chars().collect();
    let mut shaped = String::with_capacity(line.len() * 2);
    for i in 0..chars.len() {
        let c = chars[i];
        if let Some((iso, fin, init, med)) = forms(c) {
            let prev_connects = i > 0 && connects_left(chars[i - 1]);
            let next_connects = i + 1 < chars.len() && connects_right(chars[i + 1]);
            let ch = match (prev_connects, next_connects) {
                (true, true) => med.unwrap_or(fin),
                (true, false) => fin,
                (false, true) => init.unwrap_or(iso),
                (false, false) => iso,
            };
            shaped.push(ch);
        } else {
            shaped.push(c);
        }
    }
    reorder_rtl_runs(&shaped)
}

fn mirror_bracket(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '«' => '»',
        '»' => '«',
        _ => c,
    }
}

fn is_ltr_start_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '@' | '$')
}

fn is_ltr_cont_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '+' | '#' | '@' | '$')
}

fn reorder_rtl_runs(shaped: &str) -> String {
    #[derive(Debug)]
    enum Run {
        Ltr(String),
        Rtl(String),
    }

    let mut runs: Vec<Run> = Vec::new();
    let chars: Vec<char> = shaped.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let starts_ltr = is_ltr_start_char(chars[i])
            || (matches!(chars[i], '/' | '#' | '+' | '-')
                && i + 1 < chars.len()
                && chars[i + 1].is_ascii_alphanumeric());
        if starts_ltr {
            let mut s = String::new();
            while i < chars.len() {
                let c = chars[i];
                if is_ltr_start_char(c) {
                    s.push(c);
                    i += 1;
                } else if is_ltr_cont_char(c)
                    && i + 1 < chars.len()
                    && is_ltr_start_char(chars[i + 1])
                {
                    s.push(c);
                    i += 1;
                } else if c == ' '
                    && i + 1 < chars.len()
                    && is_ltr_start_char(chars[i + 1])
                {
                    s.push(c);
                    i += 1;
                } else {
                    break;
                }
            }
            runs.push(Run::Ltr(s));
        } else {
            let mut s = String::new();
            while i < chars.len() {
                let next_starts_ltr = is_ltr_start_char(chars[i])
                    || (matches!(chars[i], '/' | '#' | '+' | '-')
                        && i + 1 < chars.len()
                        && chars[i + 1].is_ascii_alphanumeric());
                if next_starts_ltr {
                    break;
                }
                s.push(mirror_bracket(chars[i]));
                i += 1;
            }
            runs.push(Run::Rtl(s));
        }
    }

    let mut visual = String::with_capacity(shaped.len());
    for run in runs.into_iter().rev() {
        match run {
            Run::Ltr(s) => visual.push_str(&s),
            Run::Rtl(s) => {
                for ch in s.chars().rev() {
                    visual.push(ch);
                }
            }
        }
    }
    visual
}

fn shape_line(line: &str) -> String {
    if !contains_arabic(line) {
        return line.to_owned();
    }
    let shaped = shape_arabic_chars(line);
    reorder_rtl_runs(&shaped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_english_unchanged() {
        assert_eq!(shape_for_display("Hello World 123"), "Hello World 123");
    }

    #[test]
    fn shapes_and_reorders_arabic_with_embedded_english() {
        let out = shape_for_display("مرحبا (Debt Manager)");
        assert!(out.contains("Debt Manager"));
        assert!(!out.contains("reganaM"));
        assert!(out.chars().any(|c| (0xFE80..=0xFEFC).contains(&(c as u32))));
    }

    #[test]
    fn input_1to1_preserves_char_count() {
        let s = "مرحبا بالعالم\nHello مرحبا";
        let out = shape_for_input_1to1(s);
        assert_eq!(out.chars().count(), s.chars().count());
    }

    #[test]
    fn code_span_1to1_preserves_ltr_and_shapes_arabic_rtl() {
        let line = r#"return fallback || new Response("التطبيق غير متاح دون اتصال", { status: 503 });"#;
        let out = shape_code_span_1to1(line);
        assert_eq!(out.chars().count(), line.chars().count());
        assert!(out.starts_with(r#"return fallback || new Response(""#));
        assert!(out.ends_with(r#"", { status: 503 });"#));
        assert!(out.chars().any(|c| (0xFE80..=0xFEFC).contains(&(c as u32))));
    }
}
