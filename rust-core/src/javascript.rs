use icu_casemap::CaseMapper;
use icu_locale_core::LanguageIdentifier;
use nantar_bridge::{Engine, Error, Result};
use num_bigint::BigUint;
use num_traits::ToPrimitive;

// ECMAScript WhiteSpace + LineTerminator includes BOM but not NEXT LINE.
fn trim(text: &str) -> &str {
    text.trim_matches(|c: char| c == '\u{feff}' || (c != '\u{85}' && c.is_whitespace()))
}

fn radix_number(digits: &str, radix: u32) -> f64 {
    // Validate even a suffix far past the overflow boundary. BigUint alone
    // would accept separators, which Number(string) does not.
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return f64::NAN;
    }
    let significant = digits.trim_start_matches('0');
    if significant.is_empty() {
        return 0.0;
    }
    if significant.len() > f64::MAX_EXP as usize {
        return f64::INFINITY;
    }
    // Round once, rather than losing precision on each multiply and add.
    BigUint::parse_bytes(significant.as_bytes(), radix)
        .and_then(|n| n.to_f64())
        .unwrap_or(f64::NAN)
}

fn number(text: &str) -> f64 {
    let s = trim(text);
    match s {
        "" => return 0.0,
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    match s.as_bytes() {
        [b'0', b'x' | b'X', ..] => radix_number(&s[2..], 16),
        [b'0', b'b' | b'B', ..] => radix_number(&s[2..], 2),
        [b'0', b'o' | b'O', ..] => radix_number(&s[2..], 8),
        // Rust also accepts "inf" and case variants, unlike ECMAScript.
        _ if s
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E')) =>
        {
            s.parse().unwrap_or(f64::NAN)
        }
        _ => f64::NAN,
    }
}

pub fn open(config: &[u8]) -> Result<Box<dyn Engine>> {
    let transform: fn(&str) -> String = match config {
        b"upper" => |s| {
            CaseMapper::new()
                .uppercase_to_string(s, &LanguageIdentifier::UNKNOWN)
                .into_owned()
        },
        b"lower" => |s| {
            CaseMapper::new()
                .lowercase_to_string(s, &LanguageIdentifier::UNKNOWN)
                .into_owned()
        },
        b"trim" => |s| trim(s).to_owned(),
        b"length" => |s| s.encode_utf16().count().to_string(),
        b"number" => |s| ryu_js::Buffer::new().format(number(s)).to_owned(),
        _ => {
            return Err(Error::config(
                "js-compat requires upper, lower, trim, length or number",
            ));
        }
    };
    Ok(Box::new(move |input: &[u8]| {
        let text = str::from_utf8(input).map_err(|_| Error::input("js-compat requires UTF-8"))?;
        Ok(transform(text).into_bytes())
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_and_number_grammar() {
        assert_eq!(trim("\u{feff}\u{2028}\u{85}λ\u{85}\u{a0}"), "\u{85}λ\u{85}");
        assert_eq!(number("\u{3000}\r\t"), 0.0);
        assert_eq!(number("-.125e+2"), -12.5);
        assert_eq!(number("\u{feff}0O77"), 63.0);
        assert_eq!(number("0B101"), 5.0);
        assert_eq!(number("+Infinity"), f64::INFINITY);
        for bad in [
            "\u{85}1", "0x", "0X1_2", "+0b1", "-0o1", "0b2", "0o8", "inf", "INFINITY", "1e", "１",
        ] {
            assert!(number(bad).is_nan(), "{bad:?}");
        }
    }

    #[test]
    fn radix_conversion_rounds_once_and_validates_the_whole_input() {
        assert_eq!(number("0x20000000000001"), 9_007_199_254_740_992.0);
        assert_eq!(number("0x20000000000003"), 9_007_199_254_740_996.0);
        assert_eq!(number(&format!("0x{}ff", "0".repeat(4096))), 255.0);
        let huge = format!("0b{}", "1".repeat(2048));
        assert_eq!(number(&huge), f64::INFINITY);
        assert!(number(&format!("{huge}2")).is_nan());
    }
}
