//! Exact induction variables. Ordinary Number consumers still see binary64.
//! Never infer a range from a type annotation, a mutable value or a call.
use super::{index, unparenthesized, Ast, Kind, Lower, NodeFlags, Storage, Symbol, ValueKind, P};
use crate::Result;

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    lo: i32,
    hi: i32,
    // Every value is divisible by this number. Zero denotes constant zero.
    multiple: u32,
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Bounds {
    fn contains_zero(self) -> bool {
        self.lo <= 0 && self.hi >= 0
    }
}

struct Int {
    code: String,
    range: Bounds,
    dynamic: bool,
}

fn literal(node: Ast) -> Option<i32> {
    let node = unparenthesized(node);
    if node.kind() == Kind::NumericLiteral {
        return node.text().parse().ok();
    }
    if node.kind() == Kind::PrefixUnaryExpression {
        let unary = node.as_prefix_unary_expression();
        let arg = unparenthesized(unary.operand());
        if unary.operator() == Kind::MinusToken && arg.kind() == Kind::NumericLiteral {
            // Do not turn -0 into +0.
            return arg
                .text()
                .parse::<i64>()
                .ok()
                .filter(|n| *n > 0)
                .and_then(|n| i32::try_from(-n).ok());
        }
    }
    None
}

struct Loop {
    name: Ast,
    start: i32,
    last: i32,
    step: i32,
}

impl Lower<'_> {
    fn writes_counter(&mut self, body: Ast, counter: P<Symbol>) -> bool {
        use Kind::*;
        let mut pending = vec![body];
        while let Some(node) = pending.pop() {
            let (op, lhs) = match node.kind() {
                BinaryExpression => {
                    let b = node.as_binary_expression();
                    (b.operator_token().kind(), b.left())
                }
                PrefixUnaryExpression => {
                    let u = node.as_prefix_unary_expression();
                    (u.operator(), u.operand())
                }
                PostfixUnaryExpression => {
                    let u = node.as_postfix_unary_expression();
                    (u.operator(), u.operand())
                }
                _ => (node.kind(), node),
            };
            if matches!(op, EqualsToken | PlusPlusToken | MinusMinusToken) || index::is_update(op) {
                let target = index::assignment_target(lhs);
                if target.kind() == Identifier && self.symbol(target).ok() == Some(counter) {
                    return true;
                }
            }
            node.for_each_child(&mut |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    fn bounded_loop(&mut self, node: Ast) -> Option<Loop> {
        use Kind::*;
        let f = node.as_for_statement();
        let init = f.initializer()?;
        if init.kind() != VariableDeclarationList
            || !init.flags().contains(NodeFlags::Let)
            || init.flags().intersects(NodeFlags::Using)
        {
            return None;
        }
        let &[decl] = init.as_variable_declaration_list().declarations().nodes() else {
            return None;
        };
        let name = decl.name()?;
        if name.kind() != Identifier
            || decl.type_node().is_some()
            || self.kind_at(name) != ValueKind::Number
        {
            return None;
        }
        let counter = self.symbol(name).ok()?;
        let start = literal(decl.initializer()?)?;
        let test = unparenthesized(f.condition()?);
        if test.kind() != BinaryExpression {
            return None;
        }
        let test = test.as_binary_expression();
        let left = unparenthesized(test.left());
        if left.kind() != Identifier || self.symbol(left).ok()? != counter {
            return None;
        }
        let end = literal(test.right())?;
        let inc = unparenthesized(f.incrementor()?);
        let (var, step) = match inc.kind() {
            PrefixUnaryExpression | PostfixUnaryExpression => {
                let (arg, op) = if inc.kind() == PrefixUnaryExpression {
                    let u = inc.as_prefix_unary_expression();
                    (u.operand(), u.operator())
                } else {
                    let u = inc.as_postfix_unary_expression();
                    (u.operand(), u.operator())
                };
                (
                    arg,
                    match op {
                        PlusPlusToken => 1,
                        MinusMinusToken => -1,
                        _ => return None,
                    },
                )
            }
            BinaryExpression => {
                let b = inc.as_binary_expression();
                let n = literal(b.right())?;
                (
                    b.left(),
                    match b.operator_token().kind() {
                        PlusEqualsToken => n,
                        MinusEqualsToken => n.checked_neg()?,
                        _ => return None,
                    },
                )
            }
            _ => return None,
        };
        if var.kind() != Identifier || self.symbol(var).ok()? != counter {
            return None;
        }
        let last = match test.operator_token().kind() {
            LessThanToken if step > 0 && start < end => end.checked_sub(1)?,
            LessThanEqualsToken if step > 0 && start <= end => end,
            GreaterThanToken if step < 0 && start > end => end.checked_add(1)?,
            GreaterThanEqualsToken if step < 0 && start >= end => end,
            _ => return None,
        };
        if self.writes_counter(f.statement(), counter) {
            return None;
        }
        Some(Loop {
            name,
            start,
            last,
            step,
        })
    }

    pub(super) fn integer_loop(&mut self, node: Ast) -> Result<bool> {
        let Some(Loop {
            name,
            start,
            last,
            step,
        }) = self.bounded_loop(node)
        else {
            return Ok(false);
        };
        let (id, local) = self.bind(name, Storage::Value)?;
        let op = if step > 0 { "<=" } else { ">=" };
        // Advance before the body so a continue, including one resumed
        // after a finally block, advances exactly once.
        let label = format!("#[allow(unused_labels)] 'ts{}:", node.pos());
        let bind = format!("let {local} = f64::from(int_{local});");
        if last.checked_add(step).is_some() {
            self.line(format!("{{ let mut cursor = {start}_i32;"));
            self.line(format!("{label} while cursor {op} {last}_i32 {{"));
            self.line(format!(
                "let int_{local} = cursor; cursor += {step}_i32; {bind}"
            ));
        } else {
            // In a monotone loop with an i32 bound, any overflowing update
            // must fail the next test. Model that terminal state explicitly.
            // LLVM can narrow an f64 induction and lose this exit at i32::MAX.
            self.line(format!("{{ let mut cursor = Some({start}_i32);"));
            self.line(format!("{label} while let Some(int_{local}) = cursor {{"));
            // At the type limit, checked_add alone detects the end of the loop.
            let limit = if step > 0 { i32::MAX } else { i32::MIN };
            if last != limit {
                self.line(format!("if !(int_{local} {op} {last}_i32) {{ break; }}"));
            }
            self.line(format!(
                "cursor = int_{local}.checked_add({step}_i32); {bind}"
            ));
        }
        let depth = self.integers.len();
        self.integers.push((
            id,
            Bounds {
                lo: start.min(last),
                hi: start.max(last),
                multiple: gcd(start.unsigned_abs(), step.unsigned_abs()),
            },
        ));
        let result = self.block(node.as_for_statement().statement());
        self.integers.truncate(depth);
        result?;
        self.line("} }");
        Ok(true)
    }

    fn exact_int(&mut self, node: Ast) -> Option<Int> {
        use Kind::*;
        let node = unparenthesized(node);
        if let Some(n) = literal(node) {
            return Some(Int {
                code: format!("({n}_i32)"),
                range: Bounds {
                    lo: n,
                    hi: n,
                    multiple: n.unsigned_abs(),
                },
                dynamic: false,
            });
        }
        if node.kind() == Identifier {
            let sym = self.symbol(node).ok()?;
            let range = self.integers.iter().rev().find(|(s, _)| *s == sym)?.1;
            return Some(Int {
                code: format!("int_{}", self.bindings.get(&sym)?.name),
                range,
                dynamic: true,
            });
        }
        if node.kind() != BinaryExpression {
            return None;
        }
        let b = node.as_binary_expression();
        let op = b.operator_token().kind();
        if !matches!(
            op,
            PlusToken | MinusToken | AsteriskToken | PercentToken | SlashToken
        ) {
            return None;
        }
        let a = self.exact_int(b.left())?;
        let b = self.exact_int(b.right())?;
        let (x, y) = (a.range, b.range);
        let multiple = match op {
            PlusToken | MinusToken | PercentToken => gcd(x.multiple, y.multiple),
            AsteriskToken => x.multiple.checked_mul(y.multiple)?,
            SlashToken if y.lo == y.hi && y.lo > 0 && x.multiple % y.lo as u32 == 0 => {
                x.multiple / y.lo as u32
            }
            _ => return None,
        };
        let (op, lo, hi) = match op {
            PlusToken => ("+", x.lo.checked_add(y.lo)?, x.hi.checked_add(y.hi)?),
            MinusToken => ("-", x.lo.checked_sub(y.hi)?, x.hi.checked_sub(y.lo)?),
            AsteriskToken => {
                if x.contains_zero() && y.lo < 0 || y.contains_zero() && x.lo < 0 {
                    return None;
                }
                let products = [
                    x.lo.checked_mul(y.lo)?,
                    x.lo.checked_mul(y.hi)?,
                    x.hi.checked_mul(y.lo)?,
                    x.hi.checked_mul(y.hi)?,
                ];
                ("*", *products.iter().min()?, *products.iter().max()?)
            }
            SlashToken => ("/", x.lo / y.lo, x.hi / y.lo),
            PercentToken if x.lo >= 0 && y.lo > 0 => ("%", 0, x.hi.min(y.hi - 1)),
            _ => return None,
        };
        Some(Int {
            code: format!("({} {op} {})", a.code, b.code),
            range: Bounds { lo, hi, multiple },
            dynamic: a.dynamic || b.dynamic,
        })
    }

    pub(super) fn integer_const(&mut self, name: Ast, init: Ast) -> Result<bool> {
        if self.integers.is_empty() {
            return Ok(false);
        }
        let Some(value) = self.exact_int(init).filter(|v| v.dynamic) else {
            return Ok(false);
        };
        if self.kind_at(name) != ValueKind::Number {
            return Ok(false);
        }
        let (id, local) = self.bind(name, Storage::Value)?;
        self.line(format!(
            "let int_{local} = {}; let {local} = f64::from(int_{local});",
            value.code
        ));
        self.integers.push((id, value.range));
        Ok(true)
    }

    pub(super) fn integer_index(&mut self, node: Ast) -> Option<String> {
        if self.integers.is_empty() {
            return None;
        }
        let n = self.exact_int(node)?;
        (n.dynamic && n.range.lo >= 0).then(|| format!("({}) as u32", n.code))
    }

    // Comparisons cannot observe the sign of zero. Only discard it on
    // the immediate remainder result, never on an operand of arithmetic.
    fn comparison_int(&mut self, node: Ast) -> Option<(String, bool)> {
        let node = unparenthesized(node);
        if node.kind() == Kind::BinaryExpression {
            let b = node.as_binary_expression();
            if b.operator_token().kind() == Kind::PercentToken {
                let lhs = self.exact_int(b.left())?;
                let rhs = self.exact_int(b.right())?;
                if rhs.range.lo > 0 {
                    return Some((
                        format!("({} % {})", lhs.code, rhs.code),
                        lhs.dynamic || rhs.dynamic,
                    ));
                }
            }
        }
        let n = self.exact_int(node)?;
        Some((n.code, n.dynamic))
    }

    pub(super) fn integer_binary(&mut self, node: Ast) -> Option<String> {
        use Kind::*;
        if self.integers.is_empty() {
            return None;
        }
        let b = node.as_binary_expression();
        let op = match b.operator_token().kind() {
            LessThanToken => "<",
            LessThanEqualsToken => "<=",
            GreaterThanToken => ">",
            GreaterThanEqualsToken => ">=",
            EqualsEqualsEqualsToken => "==",
            ExclamationEqualsEqualsToken => "!=",
            PlusToken | MinusToken | AsteriskToken | PercentToken | SlashToken => {
                let n = self.exact_int(node)?;
                return n.dynamic.then(|| format!("f64::from({})", n.code));
            }
            _ => return None,
        };
        let (a, left) = self.comparison_int(b.left())?;
        let (b, right) = self.comparison_int(b.right())?;
        (left || right).then(|| format!("({a} {op} {b})"))
    }

    pub(super) fn integer_floor(&mut self, dividend: Ast, divisor: u32) -> Option<String> {
        // For an i32 dividend and positive i32 divisor the nearest nonzero
        // fractional gap is at least 1/divisor, above binary64 roundoff.
        if self.integers.is_empty() || divisor == 0 || divisor > i32::MAX as u32 {
            return None;
        }
        let n = self.exact_int(dividend)?;
        n.dynamic
            .then(|| format!("f64::from(({}).div_euclid({divisor}_i32))", n.code))
    }
}
