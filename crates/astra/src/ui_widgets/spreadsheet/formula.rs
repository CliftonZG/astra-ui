//! Recursive-descent formula evaluator and dependency DAG with cycle detection.
//!
//! Supports arithmetic (`+ - * / ^`), comparisons (`= != < <= > >=`), parentheses,
//! cell/range references (`A1`, `B2:B10`), and core functions (`SUM`, `AVG`, `AVERAGE`,
//! `MIN`, `MAX`, `COUNT`, `IF`, `ABS`, `ROUND`).

use super::model::{CellCoord, CellError, CellRange, CellValue, SheetGrid};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Number(f64),
    Str(String),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    LParen,
    RParen,
    Comma,
    Colon,
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
}

fn tokenize(src: &str) -> Result<Vec<Tok>, CellError> {
    let bytes = src.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match b {
            b'+' => { out.push(Tok::Plus); i += 1; }
            b'-' => { out.push(Tok::Minus); i += 1; }
            b'*' => { out.push(Tok::Star); i += 1; }
            b'/' => { out.push(Tok::Slash); i += 1; }
            b'^' => { out.push(Tok::Caret); i += 1; }
            b'(' => { out.push(Tok::LParen); i += 1; }
            b')' => { out.push(Tok::RParen); i += 1; }
            b',' => { out.push(Tok::Comma); i += 1; }
            b':' => { out.push(Tok::Colon); i += 1; }
            b'=' => { out.push(Tok::Eq); i += 1; }
            b'!' if i + 1 < bytes.len() && bytes[i + 1] == b'=' => { out.push(Tok::Neq); i += 2; }
            b'<' if i + 1 < bytes.len() && bytes[i + 1] == b'=' => { out.push(Tok::Lte); i += 2; }
            b'<' if i + 1 < bytes.len() && bytes[i + 1] == b'>' => { out.push(Tok::Neq); i += 2; }
            b'<' => { out.push(Tok::Lt); i += 1; }
            b'>' if i + 1 < bytes.len() && bytes[i + 1] == b'=' => { out.push(Tok::Gte); i += 2; }
            b'>' => { out.push(Tok::Gt); i += 1; }
            b'"' => {
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += 1;
                }
                if i >= bytes.len() {
                    return Err(CellError::Parse("unterminated string".into()));
                }
                out.push(Tok::Str(src[start..i].to_string()));
                i += 1;
            }
            c if c.is_ascii_digit() || c == b'.' => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                let n: f64 = src[start..i]
                    .parse()
                    .map_err(|_| CellError::Parse("invalid number".into()))?;
                out.push(Tok::Number(n));
            }
            c if c.is_ascii_alphabetic() || c == b'$' || c == b'_' => {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'$' || bytes[i] == b'_')
                {
                    i += 1;
                }
                out.push(Tok::Ident(src[start..i].to_string()));
            }
            _ => return Err(CellError::Parse(format!("unexpected char '{}'", b as char))),
        }
    }
    Ok(out)
}

/// Extracts all direct cell dependencies referenced by a formula string (e.g., `=SUM(B2:B5)+C1`).
#[must_use]
pub fn formula_dependencies(raw: &str) -> Vec<CellCoord> {
    let Some(expr) = raw.trim().strip_prefix('=') else {
        return Vec::new();
    };
    let Ok(toks) = tokenize(expr) else {
        return Vec::new();
    };
    let mut deps = BTreeSet::new();
    let mut i = 0;
    while i < toks.len() {
        if let Tok::Ident(ref a) = toks[i] {
            let is_call = matches!(toks.get(i + 1), Some(Tok::LParen));
            if !is_call {
                if matches!(toks.get(i + 1), Some(Tok::Colon)) {
                    if let Some(Tok::Ident(ref b)) = toks.get(i + 2) {
                        if let (Some(ca), Some(cb)) = (CellCoord::parse_a1(a), CellCoord::parse_a1(b)) {
                            for c in CellRange::new(ca, cb).cells() {
                                deps.insert(c);
                            }
                            i += 3;
                            continue;
                        }
                    }
                }
                if let Some(c) = CellCoord::parse_a1(a) {
                    deps.insert(c);
                }
            }
        }
        i += 1;
    }
    deps.into_iter().collect()
}

struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
    grid: &'a SheetGrid,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn parse_comparison(&mut self) -> Result<CellValue, CellError> {
        let mut lhs = self.parse_add()?;
        while let Some(op) = self.peek().cloned() {
            let is_cmp = matches!(op, Tok::Eq | Tok::Neq | Tok::Lt | Tok::Lte | Tok::Gt | Tok::Gte);
            if !is_cmp {
                break;
            }
            self.next();
            let rhs = self.parse_add()?;
            lhs = eval_cmp(&lhs, &rhs, &op);
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<CellValue, CellError> {
        let mut lhs = self.parse_mul()?;
        while let Some(op) = self.peek().cloned() {
            if !matches!(op, Tok::Plus | Tok::Minus) {
                break;
            }
            self.next();
            let rhs = self.parse_mul()?;
            let a = lhs.as_number().ok_or(CellError::Value)?;
            let b = rhs.as_number().ok_or(CellError::Value)?;
            lhs = CellValue::Number(if op == Tok::Plus { a + b } else { a - b });
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<CellValue, CellError> {
        let mut lhs = self.parse_pow()?;
        while let Some(op) = self.peek().cloned() {
            if !matches!(op, Tok::Star | Tok::Slash) {
                break;
            }
            self.next();
            let rhs = self.parse_pow()?;
            let a = lhs.as_number().ok_or(CellError::Value)?;
            let b = rhs.as_number().ok_or(CellError::Value)?;
            if op == Tok::Slash {
                if b.abs() < 1e-12 {
                    return Err(CellError::DivZero);
                }
                lhs = CellValue::Number(a / b);
            } else {
                lhs = CellValue::Number(a * b);
            }
        }
        Ok(lhs)
    }

    fn parse_pow(&mut self) -> Result<CellValue, CellError> {
        let lhs = self.parse_unary()?;
        if matches!(self.peek(), Some(Tok::Caret)) {
            self.next();
            let rhs = self.parse_pow()?;
            let a = lhs.as_number().ok_or(CellError::Value)?;
            let b = rhs.as_number().ok_or(CellError::Value)?;
            return Ok(CellValue::Number(a.powf(b)));
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<CellValue, CellError> {
        if matches!(self.peek(), Some(Tok::Minus)) {
            self.next();
            let v = self.parse_unary()?;
            return Ok(CellValue::Number(-v.as_number().ok_or(CellError::Value)?));
        }
        if matches!(self.peek(), Some(Tok::Plus)) {
            self.next();
            return self.parse_unary();
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<CellValue, CellError> {
        match self.next() {
            Some(Tok::Number(n)) => Ok(CellValue::Number(n)),
            Some(Tok::Str(s)) => Ok(CellValue::Text(s)),
            Some(Tok::LParen) => {
                let v = self.parse_comparison()?;
                if !matches!(self.next(), Some(Tok::RParen)) {
                    return Err(CellError::Parse("expected ')'".into()));
                }
                Ok(v)
            }
            Some(Tok::Ident(ident)) => {
                if matches!(self.peek(), Some(Tok::LParen)) {
                    self.next();
                    return self.parse_call(&ident);
                }
                if ident.eq_ignore_ascii_case("true") {
                    return Ok(CellValue::Bool(true));
                }
                if ident.eq_ignore_ascii_case("false") {
                    return Ok(CellValue::Bool(false));
                }
                let coord = CellCoord::parse_a1(&ident).ok_or(CellError::Name(ident))?;
                Ok(self.grid.value_at(coord).clone())
            }
            _ => Err(CellError::Parse("unexpected token".into())),
        }
    }

    fn parse_call(&mut self, name: &str) -> Result<CellValue, CellError> {
        let mut args: Vec<Vec<CellValue>> = Vec::new();
        if !matches!(self.peek(), Some(Tok::RParen)) {
            loop {
                if let Some(Tok::Ident(a)) = self.peek().cloned() {
                    if matches!(self.toks.get(self.pos + 1), Some(Tok::Colon)) {
                        if let Some(Tok::Ident(b)) = self.toks.get(self.pos + 2).cloned() {
                            if let (Some(ca), Some(cb)) =
                                (CellCoord::parse_a1(&a), CellCoord::parse_a1(&b))
                            {
                                self.pos += 3;
                                let vals = CellRange::new(ca, cb)
                                    .cells()
                                    .into_iter()
                                    .map(|c| self.grid.value_at(c).clone())
                                    .collect();
                                args.push(vals);
                            } else {
                                args.push(vec![self.parse_comparison()?]);
                            }
                        } else {
                            args.push(vec![self.parse_comparison()?]);
                        }
                    } else {
                        args.push(vec![self.parse_comparison()?]);
                    }
                } else {
                    args.push(vec![self.parse_comparison()?]);
                }
                if matches!(self.peek(), Some(Tok::Comma)) {
                    self.next();
                } else {
                    break;
                }
            }
        }
        if !matches!(self.next(), Some(Tok::RParen)) {
            return Err(CellError::Parse("expected ')'".into()));
        }
        eval_function(&name.to_ascii_uppercase(), &args)
    }
}

fn eval_cmp(lhs: &CellValue, rhs: &CellValue, op: &Tok) -> CellValue {
    let res = match (lhs.as_number(), rhs.as_number()) {
        (Some(a), Some(b)) => match op {
            Tok::Eq => (a - b).abs() < 1e-9,
            Tok::Neq => (a - b).abs() >= 1e-9,
            Tok::Lt => a < b,
            Tok::Lte => a <= b,
            Tok::Gt => a > b,
            Tok::Gte => a >= b,
            _ => false,
        },
        _ => match op {
            Tok::Eq => lhs == rhs,
            Tok::Neq => lhs != rhs,
            _ => false,
        },
    };
    CellValue::Bool(res)
}

fn eval_function(name: &str, args: &[Vec<CellValue>]) -> Result<CellValue, CellError> {
    let flat_nums = || -> Vec<f64> {
        args.iter()
            .flat_map(|g| g.iter())
            .filter_map(CellValue::as_number)
            .collect()
    };
    match name {
        "SUM" => Ok(CellValue::Number(flat_nums().into_iter().sum())),
        "AVG" | "AVERAGE" => {
            let nums = flat_nums();
            if nums.is_empty() {
                Err(CellError::DivZero)
            } else {
                Ok(CellValue::Number(nums.iter().sum::<f64>() / nums.len() as f64))
            }
        }
        "MIN" => Ok(CellValue::Number(
            flat_nums().into_iter().fold(f64::INFINITY, f64::min),
        )),
        "MAX" => Ok(CellValue::Number(
            flat_nums().into_iter().fold(f64::NEG_INFINITY, f64::max),
        )),
        "COUNT" => Ok(CellValue::Number(flat_nums().len() as f64)),
        "ABS" => {
            let n = args.first().and_then(|v| v.first()).and_then(CellValue::as_number).ok_or(CellError::Value)?;
            Ok(CellValue::Number(n.abs()))
        }
        "ROUND" => {
            let n = args.first().and_then(|v| v.first()).and_then(CellValue::as_number).ok_or(CellError::Value)?;
            let digits = args.get(1).and_then(|v| v.first()).and_then(CellValue::as_number).unwrap_or(0.0);
            let scale = 10_f64.powi(digits as i32);
            Ok(CellValue::Number((n * scale).round() / scale))
        }
        "IF" => {
            let cond = args.first().and_then(|v| v.first()).is_some_and(CellValue::is_truthy);
            let branch = if cond { args.get(1) } else { args.get(2) };
            Ok(branch.and_then(|v| v.first()).cloned().unwrap_or(CellValue::Empty))
        }
        other => Err(CellError::Name(other.to_string())),
    }
}

/// Evaluates a single formula string against `grid`'s current cell values.
#[must_use]
pub fn evaluate_formula(raw: &str, grid: &SheetGrid) -> CellValue {
    let Some(expr) = raw.trim().strip_prefix('=') else {
        return super::model::parse_literal(raw);
    };
    let toks = match tokenize(expr) {
        Ok(t) => t,
        Err(e) => return CellValue::Error(e),
    };
    let mut parser = Parser { toks: &toks, pos: 0, grid };
    match parser.parse_comparison() {
        Ok(v) => v,
        Err(e) => CellValue::Error(e),
    }
}

/// Recalculates all formula cells in topological dependency order, flagging cycles with `#CYCLE!`.
pub fn recalculate_sheet(grid: &mut SheetGrid) {
    let formula_coords: Vec<CellCoord> = grid
        .cells
        .iter()
        .filter(|(_, rec)| rec.raw.trim_start().starts_with('='))
        .map(|(&c, _)| c)
        .collect();

    let mut deps_map: BTreeMap<CellCoord, Vec<CellCoord>> = BTreeMap::new();
    for &c in &formula_coords {
        deps_map.insert(c, formula_dependencies(grid.raw_at(c)));
    }

    let mut state: BTreeMap<CellCoord, u8> = BTreeMap::new(); // 1 = visiting, 2 = done
    let mut order: Vec<CellCoord> = Vec::new();
    let mut cycles: BTreeSet<CellCoord> = BTreeSet::new();

    for &c in &formula_coords {
        if !state.contains_key(&c) {
            dfs_topo(c, &deps_map, &mut state, &mut order, &mut cycles);
        }
    }

    for c in order {
        if cycles.contains(&c) {
            if let Some(rec) = grid.cells.get_mut(&c) {
                rec.value = CellValue::Error(CellError::Cycle);
            }
            continue;
        }
        let raw = grid.raw_at(c).to_string();
        let val = evaluate_formula(&raw, grid);
        if let Some(rec) = grid.cells.get_mut(&c) {
            rec.value = val;
        }
    }
}

fn dfs_topo(
    node: CellCoord,
    deps: &BTreeMap<CellCoord, Vec<CellCoord>>,
    state: &mut BTreeMap<CellCoord, u8>,
    order: &mut Vec<CellCoord>,
    cycles: &mut BTreeSet<CellCoord>,
) -> bool {
    state.insert(node, 1);
    let mut in_cycle = false;
    if let Some(children) = deps.get(&node) {
        for &ch in children {
            if !deps.contains_key(&ch) {
                continue;
            }
            match state.get(&ch).copied() {
                Some(1) => {
                    cycles.insert(ch);
                    cycles.insert(node);
                    in_cycle = true;
                }
                None => {
                    if dfs_topo(ch, deps, state, order, cycles) {
                        cycles.insert(node);
                        in_cycle = true;
                    }
                }
                _ => {
                    if cycles.contains(&ch) {
                        cycles.insert(node);
                        in_cycle = true;
                    }
                }
            }
        }
    }
    state.insert(node, 2);
    order.push(node);
    in_cycle
}
