pub fn scale(currency: &str) -> i64 {
    if currency == "KRW" { 1 } else { 100 }
}

pub fn parse_amount(text: &str, currency: &str) -> Result<i64, String> {
    let cleaned = text.trim().replace(',', "").replace('\u{2212}', "-").replace('−', "-");
    if cleaned.is_empty() {
        return Err("Enter an amount.".into());
    }
    if looks_like_formula(&cleaned) {
        return parse_formula_amount(&cleaned, currency);
    }
    let negative = cleaned.starts_with('-');
    let body = cleaned.trim_start_matches(['+', '-']);
    if body.is_empty() || body.chars().filter(|c| *c == '.').count() > 1 || !body.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err("Enter a number. Use -12000 for spending and 12000 for income.".into());
    }
    let scale = scale(currency);
    let minor = if scale == 1 {
        if body.contains('.') {
            return Err("KRW amounts cannot include decimals.".into());
        }
        body.parse::<i64>().map_err(|_| "Amount is too large.".to_string())?
    } else {
        let (whole, frac) = match body.split_once('.') {
            Some((w, f)) => (w, f),
            None => (body, ""),
        };
        if frac.len() > 2 {
            return Err("Foreign amounts can have up to 2 decimal places.".into());
        }
        let whole_n = if whole.is_empty() { 0 } else { whole.parse::<i64>().map_err(|_| "Amount is too large.".to_string())? };
        let frac_n = match frac.len() {
            0 => 0,
            1 => frac.parse::<i64>().unwrap_or(0) * 10,
            _ => frac.parse::<i64>().unwrap_or(0),
        };
        whole_n
            .checked_mul(100)
            .and_then(|v| v.checked_add(frac_n))
            .ok_or_else(|| "Amount is too large.".to_string())?
    };
    if minor == 0 {
        return Err("Amount cannot be 0.".into());
    }
    Ok(if negative { -minor } else { minor })
}

fn looks_like_formula(cleaned: &str) -> bool {
    let body = cleaned.trim_start_matches(['+', '-']);
    body.chars().any(|c| matches!(c, '+' | '-' | '*' | '/' | '(' | ')'))
}

fn parse_formula_amount(cleaned: &str, currency: &str) -> Result<i64, String> {
    let value = eval_formula(cleaned).ok_or_else(|| "Enter a number. Use -12000 for spending and 12000 for income.".to_string())?;
    if !value.is_finite() {
        return Err("Enter a number. Use -12000 for spending and 12000 for income.".into());
    }
    let scaled = value * scale(currency) as f64;
    let rounded = scaled.round();
    if rounded > i64::MAX as f64 || rounded < i64::MIN as f64 {
        return Err("Amount is too large.".into());
    }
    let minor = rounded as i64;
    if minor == 0 {
        return Err("Amount cannot be 0.".into());
    }
    Ok(minor)
}

pub fn from_excel_number(value: f64, currency: &str) -> i64 {
    let scale = scale(currency) as f64;
    (value * scale).round() as i64
}

pub fn eval_formula(formula: &str) -> Option<f64> {
    let text = formula.trim().trim_start_matches('=');
    if text.is_empty() || !text.chars().all(|c| c.is_ascii_digit() || "+-*/.() ".contains(c)) {
        return None;
    }
    let mut parser = Parser { chars: text.chars().filter(|c| !c.is_whitespace()).collect(), index: 0 };
    let value = parser.expr()?;
    if parser.index == parser.chars.len() { Some(value) } else { None }
}

struct Parser {
    chars: Vec<char>,
    index: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.index).copied()
    }
    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.index += 1;
        Some(ch)
    }
    fn expr(&mut self) -> Option<f64> {
        let mut value = self.term()?;
        while let Some(op) = self.peek() {
            if op != '+' && op != '-' { break; }
            self.bump();
            let rhs = self.term()?;
            value = if op == '+' { value + rhs } else { value - rhs };
        }
        Some(value)
    }
    fn term(&mut self) -> Option<f64> {
        let mut value = self.factor()?;
        while let Some(op) = self.peek() {
            if op != '*' && op != '/' { break; }
            self.bump();
            let rhs = self.factor()?;
            if op == '/' && rhs == 0.0 { return None; }
            value = if op == '*' { value * rhs } else { value / rhs };
        }
        Some(value)
    }
    fn factor(&mut self) -> Option<f64> {
        if self.peek() == Some('+') { self.bump(); return self.factor(); }
        if self.peek() == Some('-') { self.bump(); return Some(-self.factor()?); }
        if self.peek() == Some('(') {
            self.bump();
            let value = self.expr()?;
            if self.bump() != Some(')') { return None; }
            return Some(value);
        }
        let start = self.index;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit() || c == '.') {
            self.bump();
        }
        if start == self.index { return None; }
        self.chars[start..self.index].iter().collect::<String>().parse().ok()
    }
}

pub fn excel_serial_to_date(serial: f64) -> Option<(i32, u32, u32)> {
    if !serial.is_finite() || serial < 1.0 { return None; }
    let days = serial.floor() as i64;
    // Excel's day 0 is 1899-12-30, with the 1900 leap-year bug.
    let adj = if days >= 60 { days - 1 } else { days };
    let date = chrono::NaiveDate::from_ymd_opt(1899, 12, 31)?.checked_add_signed(chrono::Duration::days(adj))?;
    Some((date.year(), date.month(), date.day()))
}

use chrono::Datelike;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_won_and_euro() {
        assert_eq!(parse_amount("-12,000", "KRW").unwrap(), -12000);
        assert_eq!(parse_amount("18.32", "EUR").unwrap(), 1832);
        assert!(parse_amount("abc", "KRW").is_err());
        assert_eq!(parse_amount("6+4", "KRW").unwrap(), 10);
        assert_eq!(parse_amount("1000+500", "KRW").unwrap(), 1500);
        assert_eq!(parse_amount("(6+4)*2", "KRW").unwrap(), 20);
        assert_eq!(parse_amount("-6-4", "KRW").unwrap(), -10);
        assert_eq!(parse_amount("-(6+4)", "KRW").unwrap(), -10);
        assert_eq!(parse_amount("6.4+3.3", "KRW").unwrap(), 10);
        assert_eq!(parse_amount("1.10+0.22", "EUR").unwrap(), 132);
        assert!(parse_amount("6+", "KRW").is_err());
        assert!(parse_amount("6/0", "KRW").is_err());
    }

    #[test]
    fn evaluates_simple_formula() {
        assert_eq!(eval_formula("=4+2+1"), Some(7.0));
        assert_eq!(eval_formula("=-600000+27455"), Some(-572545.0));
    }

    #[test]
    fn converts_excel_serial() {
        assert_eq!(excel_serial_to_date(43166.0), Some((2018, 3, 7)));
    }
}
