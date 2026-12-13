//! Case-, accent- and script-insensitive subsequence matching.

/// Latin spelling of a letter that Unicode does not decompose (`ł`, `ø`, `ß`,
/// …) or of a Cyrillic letter; `Some("")` marks letters with no Latin value
/// (the soft/hard signs), `None` means "decompose it instead".
///
/// Where a letter has competing romanizations, the spelling is chosen so the
/// common ones are all subsequences of it (`ё` → `yoe` matches both "yolka"
/// and "elka", `й` → `yi` both "tolstoy" and "tolstoi"), because matching is
/// subsequence-based rather than exact.
fn fold_form(c: char) -> Option<&'static str> {
    Some(match c {
        'ß' => "ss",
        'þ' => "th",
        'æ' => "ae",
        'œ' => "oe",
        'ı' | 'и' | 'і' => "i",
        'ł' | 'л' => "l",
        'đ' | 'ð' | 'д' => "d",
        'ħ' => "h",
        'ŋ' | 'н' => "n",
        'ŧ' | 'т' => "t",
        'ø' | 'о' => "o",
        'е' | 'э' => "e",
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' | 'ґ' => "g",
        'ё' => "yoe",
        'ж' => "zh",
        'з' => "z",
        'й' | 'ы' | 'ї' => "yi",
        'к' => "k",
        'м' => "m",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'у' | 'ў' => "u",
        'ф' => "f",
        'х' => "kh",
        'ц' => "ts",
        'ч' => "tch",
        'ш' => "sh",
        'щ' => "shch",
        'ъ' | 'ь' => "",
        'ю' => "yu",
        'я' => "ya",
        'є' => "ye",
        'ј' => "j",
        'љ' => "lj",
        'њ' => "nj",
        'ћ' => "c",
        'ђ' => "dj",
        'џ' | 'ѕ' => "dz",
        'ќ' => "kj",
        'ѓ' => "gj",
        _ => return None,
    })
}

/// One character in its matching form: lowercased, transliterated or
/// compatibility-decomposed, combining marks dropped. Unused slots stay `'\0'`.
fn fold(c: char) -> [char; 4] {
    let mut out = ['\0'; 4];
    if c.is_ascii() {
        out[0] = c;
        return out;
    }
    if let Some(spelled) = fold_form(c) {
        for (slot, folded) in out.iter_mut().zip(spelled.chars()) {
            *slot = folded;
        }
        return out;
    }
    let mut len = 0;
    unicode_normalization::char::decompose_compatible(c, |d| {
        if len < out.len() && !unicode_normalization::char::is_combining_mark(d) {
            out[len] = d;
            len += 1;
        }
    });
    out
}

/// Case-, accent- and script-insensitive characters of `text` (`Björk` →
/// `bjork`, `Straße` → `strasse`, `Кино` → `kino`).
fn folded(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars()
        .flat_map(char::to_lowercase)
        .flat_map(fold)
        .filter(|&c| c != '\0')
}

/// A query folded once, for subsequence-matching many texts with the same
/// needle (list filters run this per row on every keystroke).
pub struct FuzzyQuery {
    needles: Vec<char>,
}

impl FuzzyQuery {
    pub fn new(query: &str) -> Self {
        Self {
            needles: folded(query).collect(),
        }
    }

    /// Whether the query characters appear in `text` in order, ignoring case,
    /// accents, and compatibility forms (`motörhead` matches `Motorhead`).
    pub fn matches(&self, text: &str) -> bool {
        if self.needles.is_empty() {
            return true;
        }
        let mut needles = self.needles.iter().copied().peekable();
        for c in folded(text) {
            if needles.peek() == Some(&c) {
                needles.next();
            }
        }
        needles.peek().is_none()
    }

    /// Relevance of the best subsequence match: rewards exact, prefix,
    /// substring and word-boundary hits, and penalizes gaps between letters.
    pub fn score(&self, text: &str) -> Option<i32> {
        if self.needles.is_empty() {
            return Some(0);
        }
        let chars: Vec<char> = folded(text).collect();
        let needle = self.needles.as_slice();
        let mut matched = 0;
        let mut score = 0;
        let mut previous = None;
        for (index, &c) in chars.iter().enumerate() {
            if needle[matched] == c {
                score += 10;
                match previous {
                    Some(p) if index == p + 1 => score += 5,
                    Some(p) => score -= i32::try_from(index - p - 1).unwrap_or(i32::MAX),
                    None if index == 0 || is_boundary(chars[index - 1]) => score += 8,
                    None => score -= i32::try_from(index).unwrap_or(i32::MAX),
                }
                previous = Some(index);
                matched += 1;
                if matched == needle.len() {
                    break;
                }
            }
        }
        if matched != needle.len() {
            return None;
        }
        if chars.as_slice() == needle {
            score += 100;
        } else if chars.starts_with(needle) {
            score += 30;
        } else if chars.windows(needle.len()).any(|window| window == needle) {
            score += 20;
        }
        Some(score)
    }
}

fn is_boundary(c: char) -> bool {
    c.is_whitespace() || matches!(c, '-' | '_' | '/' | ':' | '(' | ')')
}
