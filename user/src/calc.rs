#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalcError {
    Empty,
    UnexpectedChar(char),
    UnexpectedEnd,
    UnmatchedParen,
    DivisionByZero,
    Overflow,
    TooDeep,
}

const MAX_DEPTH: usize = 64;

pub fn eval(input: &str) -> Result<i64, CalcError> {
    let mut parser = Parser::new(input.as_bytes());
    parser.skip_ws();
    if parser.is_eof() {
        return Err(CalcError::Empty);
    }
    let value = parser.parse_expr()?;
    parser.skip_ws();
    if let Some(ch) = parser.peek_char() {
        return Err(CalcError::UnexpectedChar(ch));
    }
    Ok(value)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            depth: 0,
        }
    }

    fn enter(&mut self) -> Result<(), CalcError> {
        if self.depth >= MAX_DEPTH {
            return Err(CalcError::TooDeep);
        }
        self.depth += 1;
        Ok(())
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_char(&self) -> Option<char> {
        let rest = self.bytes.get(self.pos..)?;
        if rest.is_empty() {
            return None;
        }
        core::str::from_utf8(rest)
            .ok()
            .and_then(|s| s.chars().next())
            .or_else(|| Some(rest[0] as char))
    }

    fn next(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_expr(&mut self) -> Result<i64, CalcError> {
        let mut lhs = self.parse_term()?;
        loop {
            self.skip_ws();
            match self.peek() {
                Some(b'+') => {
                    self.pos += 1;
                    let rhs = self.parse_term()?;
                    lhs = lhs.checked_add(rhs).ok_or(CalcError::Overflow)?;
                }
                Some(b'-') => {
                    self.pos += 1;
                    let rhs = self.parse_term()?;
                    lhs = lhs.checked_sub(rhs).ok_or(CalcError::Overflow)?;
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_term(&mut self) -> Result<i64, CalcError> {
        let mut lhs = self.parse_unary()?;
        loop {
            self.skip_ws();
            match self.peek() {
                Some(b'*') => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    lhs = lhs.checked_mul(rhs).ok_or(CalcError::Overflow)?;
                }
                Some(b'/') => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    if rhs == 0 {
                        return Err(CalcError::DivisionByZero);
                    }
                    lhs = lhs.checked_div(rhs).ok_or(CalcError::Overflow)?;
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<i64, CalcError> {
        self.skip_ws();
        match self.peek() {
            Some(b'-') => {
                self.enter()?;
                self.pos += 1;
                self.skip_ws();
                let res = if self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    self.parse_neg_number()
                } else {
                    self.parse_unary()
                        .and_then(|v| v.checked_neg().ok_or(CalcError::Overflow))
                };
                self.leave();
                res
            }
            Some(b'+') => {
                self.enter()?;
                self.pos += 1;
                let res = self.parse_unary();
                self.leave();
                res
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_neg_number(&mut self) -> Result<i64, CalcError> {
        let mut val: i64 = 0;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.pos += 1;
                let digit = (b - b'0') as i64;
                val = val
                    .checked_mul(10)
                    .and_then(|v| v.checked_sub(digit))
                    .ok_or(CalcError::Overflow)?;
            } else {
                break;
            }
        }
        Ok(val)
    }

    fn parse_primary(&mut self) -> Result<i64, CalcError> {
        self.skip_ws();
        match self.peek() {
            Some(b'(') => {
                self.enter()?;
                self.pos += 1;
                let val = self.parse_expr();
                self.leave();
                let val = val?;
                self.skip_ws();
                match self.next() {
                    Some(b')') => Ok(val),
                    Some(_) | None => Err(CalcError::UnmatchedParen),
                }
            }
            Some(b) if b.is_ascii_digit() => self.parse_number(),
            Some(_) => Err(CalcError::UnexpectedChar(self.peek_char().unwrap_or('?'))),
            None => Err(CalcError::UnexpectedEnd),
        }
    }

    fn parse_number(&mut self) -> Result<i64, CalcError> {
        let mut val: i64 = 0;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.pos += 1;
                let digit = (b - b'0') as i64;
                val = val
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(digit))
                    .ok_or(CalcError::Overflow)?;
            } else {
                break;
            }
        }
        Ok(val)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precedence_and_basic_ops() {
        assert_eq!(eval("3 + 4 * 2"), Ok(11));
        assert_eq!(eval("(3 + 4) * 2"), Ok(14));
        assert_eq!(eval("10 - 3 - 2"), Ok(5));
        assert_eq!(eval("20 / 4 / 2"), Ok(2));
    }

    #[test]
    fn unary_minus() {
        assert_eq!(eval("-5 + 3"), Ok(-2));
        assert_eq!(eval("--5"), Ok(5));
        assert_eq!(eval("-(3 + 4) * 2"), Ok(-14));
    }

    #[test]
    fn errors() {
        assert_eq!(eval(""), Err(CalcError::Empty));
        assert_eq!(eval("   "), Err(CalcError::Empty));
        assert_eq!(eval("10 / 0"), Err(CalcError::DivisionByZero));
        assert_eq!(eval("(1 + 2"), Err(CalcError::UnmatchedParen));
        assert_eq!(eval("1 + 2)"), Err(CalcError::UnexpectedChar(')')));
        assert_eq!(eval("1 +"), Err(CalcError::UnexpectedEnd));
    }
}
