//! Pure-Rust input masking and live formatting for structured fields
//! (phone numbers, payment cards, OTP codes, dates, and IBANs).

/// Kind of token inside an [`InputMask`] pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskToken {
    /// ASCII digit `'0'..='9'` (`#`).
    Digit,
    /// ASCII letter (`A`).
    Alpha,
    /// ASCII letter or digit (`*`).
    AlphaNum,
    /// Fixed separator character inserted automatically.
    Literal(char),
}

/// Declarative input mask compiled from a compact pattern string (`#`, `A`, `*`, literals).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputMask {
    tokens: Vec<MaskToken>,
}

impl InputMask {
    /// Compiles a mask pattern (`'#'` digit, `'A'` alpha, `'*'` alphanumeric, else literal).
    #[must_use]
    pub fn new(pattern: &str) -> Self {
        let tokens = pattern
            .chars()
            .map(|c| match c {
                '#' => MaskToken::Digit,
                'A' => MaskToken::Alpha,
                '*' => MaskToken::AlphaNum,
                other => MaskToken::Literal(other),
            })
            .collect();
        Self { tokens }
    }

    /// Formats raw user input according to the mask, dropping invalid characters.
    #[must_use]
    pub fn format(&self, raw: &str) -> String {
        let mut out = String::new();
        let mut chars = raw.chars().peekable();
        for &tok in &self.tokens {
            match tok {
                MaskToken::Literal(lit) => {
                    if chars.peek().is_some() {
                        out.push(lit);
                    } else {
                        break;
                    }
                }
                MaskToken::Digit => {
                    if let Some(ch) = chars.by_ref().find(|c| c.is_ascii_digit()) {
                        out.push(ch);
                    } else {
                        break;
                    }
                }
                MaskToken::Alpha => {
                    if let Some(ch) = chars.by_ref().find(|c| c.is_ascii_alphabetic()) {
                        out.push(ch);
                    } else {
                        break;
                    }
                }
                MaskToken::AlphaNum => {
                    if let Some(ch) = chars.by_ref().find(|c| c.is_ascii_alphanumeric()) {
                        out.push(ch);
                    } else {
                        break;
                    }
                }
            }
        }
        out
    }

    /// Extracts only the unmasked payload characters matching non-literal slots.
    #[must_use]
    pub fn unmask(&self, formatted: &str) -> String {
        let mut out = String::new();
        for ch in formatted.chars() {
            if ch.is_ascii_alphanumeric() {
                out.push(ch);
            }
        }
        out
    }

    /// Returns whether `raw` completely satisfies every non-literal slot in the mask.
    #[must_use]
    pub fn is_complete(&self, raw: &str) -> bool {
        let required = self
            .tokens
            .iter()
            .filter(|t| !matches!(t, MaskToken::Literal(_)))
            .count();
        self.unmask(&self.format(raw)).len() == required
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_card_and_otp_masks_format_and_validate() {
        let phone = InputMask::new("(###) ###-####");
        assert_eq!(phone.format("4155550199"), "(415) 555-0199");
        assert_eq!(phone.format("41555"), "(415) 55");
        assert!(phone.is_complete("4155550199"));
        assert!(!phone.is_complete("415555019"));

        let card = InputMask::new("#### #### #### ####");
        assert_eq!(card.format("4242424242424242"), "4242 4242 4242 4242");

        let otp = InputMask::new("###-###");
        assert_eq!(otp.format("12ab3456"), "123-456");
        assert_eq!(otp.unmask("123-456"), "123456");
    }
}
