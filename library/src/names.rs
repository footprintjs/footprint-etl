//! When are two names the same? Capital letters do not matter, and neither does which sign
//! stands between the parts. Every letter and every digit counts, in all alphabets.

/// The name without what does not matter in it: `Node-11.2`, `node11_2` and `NODE 11 2` are the
/// same, `node-1-12` is another one. A sign that does not only separate stays as it is.
pub fn plain(name: &str) -> String {
    #[derive(PartialEq, Clone, Copy)]
    enum Part {
        Nothing,
        Digit,
        Other,
    }
    let (mut out, mut before) = (String::with_capacity(name.len() + 4), Part::Nothing);
    for sign in name.chars().flat_map(char::to_lowercase) {
        let part = match sign {
            '-' | '_' | '.' => Part::Nothing,
            _ if sign.is_whitespace() => Part::Nothing,
            _ if sign.is_numeric() => Part::Digit,
            _ => Part::Other,
        };
        if part != Part::Nothing {
            if part != before && !out.is_empty() {
                out.push('-');
            }
            out.push(sign);
        }
        before = part;
    }
    // Nothing but signs that separate. Without them all such names would be the same one.
    if out.is_empty() { name.into() } else { out }
}

/// May a name from outside get into our tables? It must be short, and one line of visible text.
pub fn is_usable(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 200 && !name.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_does_not_matter_is_dropped() {
        for same in ["Node-11.2", "node11_2", "NODE 11 2", "-node--11-2-"] {
            assert_eq!(plain(same), "node-11-2");
        }
        for other in ["node-1-12", "node112", "node-11-02", "nöde-11-2", "node-11-2a", "node/11/2", "nod-11-2", "node-11-2-2"] {
            assert_ne!(plain(other), "node-11-2", "{other}");
        }
        // Finding: these two were the same.
        assert_ne!(plain("müller-1"), plain("möller-1"));
        assert_eq!(plain("MÜLLER 1"), "müller-1");
        assert_ne!(plain("東京-1"), plain("大阪-1"));
        // Nothing but signs that separate: then they are all that this name has.
        assert_ne!(plain("..."), plain("---"));
        assert_ne!(plain("..."), "");
    }

    #[test]
    fn a_name_from_outside_is_one_short_line() {
        assert!(is_usable("srv-1") && is_usable("Müller 1"));
        assert!(!is_usable("") && !is_usable(" ") && !is_usable("a\nb") && !is_usable("\u{1b}[2J") && !is_usable(&"x".repeat(201)));
    }
}
