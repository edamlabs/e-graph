//! A function's traits, as `docs/spec/12-INTRINSICS.md` reads them in Python, and the file's main guard.

use ruff_python_ast::{CmpOp, Expr, Stmt, StmtFunctionDef};

use crate::bank::python as bank;
use crate::facts::{Callable, Traits, Visibility};

/// The body a definition sits directly in.
#[derive(Clone, Default)]
pub(crate) enum Home {
    #[default]
    Module,
    /// A class body: the class's name.
    Class(String),
    Function,
}

impl Home {
    /// The traits of a function defined here.
    pub(crate) fn traits(&self, def: &StmtFunctionDef) -> Traits {
        let name = def.name.as_str();
        let (callable, owner) = match self {
            Self::Module => (Callable::Function, None),
            Self::Class(class) => (Callable::Method, Some(class.clone())),
            Self::Function => (Callable::Nested, None),
        };
        let visibility = match (callable, name) {
            (Callable::Nested, _) => None,
            (_, dunder) if dunder.starts_with(bank::DUNDER) && dunder.ends_with(bank::DUNDER) => {
                Some(Visibility::Public)
            }
            (_, private) if private.starts_with(bank::PRIVATE) => Some(Visibility::Private),
            _ => Some(Visibility::Public),
        };
        let test = match &owner {
            Some(class) => class.starts_with(bank::TEST_CLASS),
            None => callable == Callable::Function && name.starts_with(bank::TEST),
        };
        let mut decorators = def
            .decorator_list
            .iter()
            .filter_map(|decorator| dotted(&decorator.expression))
            .collect::<Vec<_>>();
        decorators.sort();
        decorators.dedup();
        Traits {
            callable,
            owner,
            visibility,
            asynchronous: def.is_async,
            test,
            entry: false,
            decorators,
        }
    }
}

/// The dotted name of a decorator, its call arguments dropped; `None` for any other shape.
fn dotted(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Name(name) => Some(name.id.as_str().to_owned()),
        Expr::Attribute(access) => dotted(&access.value).map(|base| format!("{base}.{}", access.attr.as_str())),
        Expr::Call(call) => dotted(&call.func),
        _ => None,
    }
}

/// Whether the module has a top-level `if __name__ == "__main__"`, in either operand order.
pub(crate) fn guarded(body: &[Stmt]) -> bool {
    let is_name = |expr: &Expr| matches!(expr, Expr::Name(name) if name.id.as_str() == bank::NAME);
    let is_main = |expr: &Expr| matches!(expr, Expr::StringLiteral(text) if text.value.to_str() == bank::MAIN);
    body.iter().any(|stmt| match stmt {
        Stmt::If(found) => match &*found.test {
            Expr::Compare(cmp) => match (&*cmp.ops, cmp.operands.as_ref()) {
                ([CmpOp::Eq], [left, right]) => (is_name(left) && is_main(right)) || (is_main(left) && is_name(right)),
                _ => false,
            },
            _ => false,
        },
        _ => false,
    })
}
