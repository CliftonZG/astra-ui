//! Safe pure-Rust mathematical expression evaluator and scientific formatter.
//!
//! Useful for calculators, engineering spreadsheets, lab notebooks, and interactive
//! math/physics GUIs without pulling in unsafe scripting runtimes.

/// Evaluates an arithmetic expression supporting `+ - * / ^ ( )`, unary `-`,
/// constants `pi`/`e`, and functions `sin`, `cos`, `tan`, `sqrt`, `abs`, `ln`, `log10`.
pub fn eval_expr(input: &str) -> Result<f64, String> {
    let mut parser = Parser {
        src: input.as_bytes(),
        pos: 0,
    };
    let val = parser.parse_add_sub()?;
    parser.skip_ws();
    if parser.pos < parser.src.len() {
        return Err(format!("Unexpected token at position {}", parser.pos));
    }
    Ok(val)
}

/// Formats a floating-point value in compact engineering/scientific notation.
#[must_use]
pub fn format_sig_figs(value: f64, sig_figs: usize) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    let figs = sig_figs.clamp(1, 15);
    if value == 0.0 {
        return format!("{:.*}", figs.saturating_sub(1), 0.0);
    }
    let mag = value.abs().log10().floor();
    if (-3.0..6.0).contains(&mag) {
        let dec = (figs as i32 - 1 - mag as i32).max(0) as usize;
        format!("{value:.dec$}")
    } else {
        let dec = figs.saturating_sub(1);
        format!("{value:.dec$e}")
    }
}

struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn skip_ws(&mut self) {
        while self.pos < self.src.len() && self.src[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.src.get(self.pos).copied()
    }

    fn parse_add_sub(&mut self) -> Result<f64, String> {
        let mut lhs = self.parse_mul_div()?;
        loop {
            match self.peek() {
                Some(b'+') => {
                    self.pos += 1;
                    lhs += self.parse_mul_div()?;
                }
                Some(b'-') => {
                    self.pos += 1;
                    lhs -= self.parse_mul_div()?;
                }
                _ => return Ok(lhs),
            }
        }
    }

    fn parse_mul_div(&mut self) -> Result<f64, String> {
        let mut lhs = self.parse_pow()?;
        loop {
            match self.peek() {
                Some(b'*') => {
                    self.pos += 1;
                    lhs *= self.parse_pow()?;
                }
                Some(b'/') => {
                    self.pos += 1;
                    let rhs = self.parse_pow()?;
                    if rhs == 0.0 {
                        return Err("Division by zero".to_owned());
                    }
                    lhs /= rhs;
                }
                _ => return Ok(lhs),
            }
        }
    }

    fn parse_pow(&mut self) -> Result<f64, String> {
        let base = self.parse_unary()?;
        if self.peek() == Some(b'^') {
            self.pos += 1;
            let exp = self.parse_pow()?;
            Ok(base.powf(exp))
        } else {
            Ok(base)
        }
    }

    fn parse_unary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some(b'-') => {
                self.pos += 1;
                Ok(-self.parse_unary()?)
            }
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary()
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<f64, String> {
        self.skip_ws();
        let Some(&ch) = self.src.get(self.pos) else {
            return Err("Unexpected end of expression".to_owned());
        };
        if ch == b'(' {
            self.pos += 1;
            let val = self.parse_add_sub()?;
            if self.peek() != Some(b')') {
                return Err("Missing closing ')'".to_owned());
            }
            self.pos += 1;
            return Ok(val);
        }
        if ch.is_ascii_alphabetic() {
            let start = self.pos;
            while self.pos < self.src.len() && self.src[self.pos].is_ascii_alphanumeric() {
                self.pos += 1;
            }
            let ident = std::str::from_utf8(&self.src[start..self.pos])
                .map_err(|_| "Invalid UTF-8")?;
            return match ident {
                "pi" => Ok(std::f64::consts::PI),
                "e" => Ok(std::f64::consts::E),
                fn_name => {
                    if self.peek() != Some(b'(') {
                        return Err(format!("Unknown identifier '{fn_name}'"));
                    }
                    self.pos += 1;
                    let arg = self.parse_add_sub()?;
                    if self.peek() != Some(b')') {
                        return Err("Missing ')' after function argument".to_owned());
                    }
                    self.pos += 1;
                    match fn_name {
                        "sin" => Ok(arg.sin()),
                        "cos" => Ok(arg.cos()),
                        "tan" => Ok(arg.tan()),
                        "sqrt" => Ok(arg.sqrt()),
                        "abs" => Ok(arg.abs()),
                        "ln" => Ok(arg.ln()),
                        "log10" => Ok(arg.log10()),
                        _ => Err(format!("Unknown function '{fn_name}'")),
                    }
                }
            };
        }
        let start = self.pos;
        while self.pos < self.src.len()
            && (self.src[self.pos].is_ascii_digit() || self.src[self.pos] == b'.')
        {
            self.pos += 1;
        }
        if start == self.pos {
            return Err(format!("Expected number at position {}", self.pos));
        }
        let num_str =
            std::str::from_utf8(&self.src[start..self.pos]).map_err(|_| "Invalid UTF-8")?;
        num_str
            .parse::<f64>()
            .map_err(|e| format!("Invalid number '{num_str}': {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_precedence_functions_and_errors_cleanly() {
        assert_eq!(eval_expr("2 + 3 * 4^2").unwrap(), 50.0);
        assert!((eval_expr("sin(pi / 2) + sqrt(16)").unwrap() - 5.0).abs() < 1e-9);
        assert!(eval_expr("1 / 0").is_err());
        assert_eq!(format_sig_figs(1234.56, 4), "1235");
        assert_eq!(format_sig_figs(0.000123, 3), "1.23e-4");
    }
}
