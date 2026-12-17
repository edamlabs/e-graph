//! What Python's complexity and nesting count, and where a byte offset falls: Archify's measures of one function.

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{BoolOp, Comprehension, ExceptHandler, Expr, MatchCase, Pattern, Stmt};
use ruff_text_size::TextSize;

/// Line starts of a text, breaking on `\r\n`, `\r` and `\n`.
pub(crate) struct Lines(Vec<usize>);

impl Lines {
    pub(crate) fn of(text: &str) -> Self {
        let bytes = text.as_bytes();
        let starts = bytes.iter().enumerate().filter_map(|(i, &b)| match b {
            b'\n' => Some(i + 1),
            b'\r' if bytes.get(i + 1) != Some(&b'\n') => Some(i + 1),
            _ => None,
        });
        Self(std::iter::once(0).chain(starts).collect())
    }

    /// 1-based line holding a byte offset.
    pub(crate) fn line(&self, at: TextSize) -> u32 {
        u32::try_from(self.0.partition_point(|&start| start <= at.to_usize())).unwrap_or(u32::MAX)
    }
}

/// Complexity and nesting of one function body; nested functions and classes are not its own.
#[derive(Default)]
pub(crate) struct Measure {
    pub(crate) complexity: u32,
    pub(crate) nesting: u32,
    depth: u32,
}

impl Measure {
    pub(crate) fn of(body: &[Stmt]) -> Self {
        let mut measure = Self {
            complexity: 1,
            ..Self::default()
        };
        measure.visit_body(body);
        measure
    }

    /// A capture or a bare wildcard matches anything: such a case adds no path.
    fn of_irrefutable(pattern: &Pattern) -> bool {
        matches!(pattern, Pattern::MatchAs(found) if found.pattern.is_none())
    }
}

impl<'a> Visitor<'a> for Measure {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let (paths, block) = match stmt {
            Stmt::FunctionDef(_) | Stmt::ClassDef(_) => return,
            Stmt::If(found) => (
                1 + found.elif_else_clauses.iter().filter(|c| c.test.is_some()).count(),
                true,
            ),
            Stmt::For(_) | Stmt::While(_) => (1, true),
            Stmt::With(_) | Stmt::Try(_) | Stmt::Match(_) => (0, true),
            _ => (0, false),
        };
        self.complexity += u32::try_from(paths).unwrap_or(u32::MAX);
        self.depth += u32::from(block);
        self.nesting = self.nesting.max(self.depth);
        visitor::walk_stmt(self, stmt);
        self.depth -= u32::from(block);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        self.complexity += match expr {
            Expr::If(_) => 1,
            Expr::BoolOp(found) if matches!(found.op, BoolOp::And | BoolOp::Or) => {
                u32::try_from(found.values.len().saturating_sub(1)).unwrap_or(u32::MAX)
            }
            _ => 0,
        };
        visitor::walk_expr(self, expr);
    }

    fn visit_comprehension(&mut self, comprehension: &'a Comprehension) {
        self.complexity += 1 + u32::try_from(comprehension.ifs.len()).unwrap_or(u32::MAX);
        visitor::walk_comprehension(self, comprehension);
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        self.complexity += 1;
        visitor::walk_except_handler(self, handler);
    }

    fn visit_match_case(&mut self, case: &'a MatchCase) {
        self.complexity += u32::from(case.guard.is_some() || !Self::of_irrefutable(&case.pattern));
        visitor::walk_match_case(self, case);
    }
}
