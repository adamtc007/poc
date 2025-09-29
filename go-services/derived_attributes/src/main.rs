use serde::Serialize;
use serde_json::{Value as J, json};

use std::collections::HashMap;

/// ---------- Explanation (trace) ----------

#[derive(Debug, Clone, Serialize)]
struct TraceNode {
    op: String,
    note: Option<String>,
    // Inputs as already-evaluated values (for readability)
    args: Vec<J>,
    // Child steps (e.g., condition then branch, etc.)
    children: Vec<TraceNode>,
    // Final result produced by this node
    result: J,
}

impl TraceNode {
    fn leaf(op: &str, note: impl Into<Option<String>>, args: Vec<J>, result: J) -> Self {
        TraceNode {
            op: op.to_string(),
            note: note.into(),
            args,
            children: vec![],
            result,
        }
    }

    fn with_children(
        op: &str,
        note: impl Into<Option<String>>,
        args: Vec<J>,
        children: Vec<TraceNode>,
        result: J,
    ) -> Self {
        TraceNode {
            op: op.to_string(),
            note: note.into(),
            args,
            children,
            result,
        }
    }
}

/// ---------- Expression DSL ----------
/// Minimal set to cover typical KYC onboarding transforms.
#[derive(Debug, Clone)]
enum Expr {
    Const(J),
    Attr(&'static str), // reference input or another derived attr
    If {
        cond: Box<Expr>,
        then_br: Box<Expr>,
        else_br: Box<Expr>,
    },
    Eq(Box<Expr>, Box<Expr>),
    Gt(Box<Expr>, Box<Expr>),
    Ge(Box<Expr>, Box<Expr>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
    Not(Box<Expr>),
    Add(Vec<Expr>),                  // numeric sum (f64)
    Concat(Vec<Expr>, &'static str), // string concat with delimiter
    Coalesce(Vec<Expr>),             // first non-null
}

/// ---------- Engine context ----------

struct Engine<'a> {
    inputs: HashMap<&'a str, J>,
    derived: HashMap<&'a str, Expr>,
    cache: HashMap<&'a str, (J, TraceNode)>,
    stack: Vec<&'a str>, // cycle detection
}

impl<'a> Engine<'a> {
    fn new(inputs: HashMap<&'a str, J>, derived: HashMap<&'a str, Expr>) -> Self {
        Engine {
            inputs,
            derived,
            cache: HashMap::new(),
            stack: vec![],
        }
    }

    fn get_attr(&mut self, key: &'a str) -> (J, TraceNode) {
        // 1) Input wins if present
        if let Some(v) = self.inputs.get(key) {
            return (
                v.clone(),
                TraceNode::leaf("attr", Some(format!("input:{key}")), vec![], v.clone()),
            );
        }
        // 2) Derived attribute
        if let Some((v, t)) = self.cache.get(key) {
            return (v.clone(), t.clone());
        }
        if let Some(expr) = self.derived.get(key) {
            // cycle detection
            if self.stack.contains(&key) {
                return (
                    J::Null,
                    TraceNode::leaf(
                        "error",
                        Some(format!("cycle detected while computing '{key}'")),
                        vec![],
                        J::Null,
                    ),
                );
            }
            self.stack.push(key);
            let (v, tr) = self.eval(expr.clone());
            self.stack.pop();
            self.cache.insert(key, (v.clone(), tr.clone()));
            return (v, tr);
        }
        // 3) Missing entirely
        (
            J::Null,
            TraceNode::leaf("attr", Some(format!("missing:{key}")), vec![], J::Null),
        )
    }

    fn eval(&mut self, e: Expr) -> (J, TraceNode) {
        use Expr::*;
        match e {
            Const(v) => (v.clone(), TraceNode::leaf("const", None, vec![], v.clone())),
            Attr(k) => self.get_attr(k),
            If {
                cond,
                then_br,
                else_br,
            } => {
                let (cv, ct) = self.eval(*cond);
                let truthy = is_truthy(&cv);
                let (bv, bt) = if truthy {
                    self.eval(*then_br)
                } else {
                    self.eval(*else_br)
                };
                let note = Some(format!("cond={truthy}"));
                (
                    bv.clone(),
                    TraceNode::with_children("if", note, vec![cv], vec![ct, bt.clone()], bv),
                )
            }
            Eq(l, r) => {
                let (lv, lt) = self.eval(*l);
                let (rv, rt) = self.eval(*r);
                let out = J::Bool(eq_json(&lv, &rv));
                (
                    out.clone(),
                    TraceNode::with_children("eq", None, vec![lv, rv], vec![lt, rt], out),
                )
            }
            Gt(l, r) => {
                let (lv, lt) = self.eval(*l);
                let (rv, rt) = self.eval(*r);
                let out = J::Bool(
                    to_f64(&lv)
                        .zip(to_f64(&rv))
                        .map(|(a, b)| a > b)
                        .unwrap_or(false),
                );
                (
                    out.clone(),
                    TraceNode::with_children("gt", None, vec![lv, rv], vec![lt, rt], out),
                )
            }
            Ge(l, r) => {
                let (lv, lt) = self.eval(*l);
                let (rv, rt) = self.eval(*r);
                let out = J::Bool(
                    to_f64(&lv)
                        .zip(to_f64(&rv))
                        .map(|(a, b)| a >= b)
                        .unwrap_or(false),
                );
                (
                    out.clone(),
                    TraceNode::with_children("ge", None, vec![lv, rv], vec![lt, rt], out),
                )
            }
            And(vs) => {
                let mut children = vec![];
                let mut args = vec![];
                let mut ok = true;
                for e in vs {
                    let (v, t) = self.eval(e);
                    ok = ok && is_truthy(&v);
                    args.push(v);
                    children.push(t);
                }
                let out = J::Bool(ok);
                (
                    out.clone(),
                    TraceNode::with_children("and", None, args, children, out),
                )
            }
            Or(vs) => {
                let mut children = vec![];
                let mut args = vec![];
                let mut ok = false;
                for e in vs {
                    let (v, t) = self.eval(e);
                    ok = ok || is_truthy(&v);
                    args.push(v);
                    children.push(t);
                }
                let out = J::Bool(ok);
                (
                    out.clone(),
                    TraceNode::with_children("or", None, args, children, out),
                )
            }
            Not(x) => {
                let (v, t) = self.eval(*x);
                let out = J::Bool(!is_truthy(&v));
                (
                    out.clone(),
                    TraceNode::with_children("not", None, vec![v], vec![t], out),
                )
            }
            Add(terms) => {
                let mut sum = 0.0_f64;
                let mut children = vec![];
                let mut args = vec![];
                for e in terms {
                    let (v, t) = self.eval(e);
                    sum += to_f64(&v).unwrap_or(0.0);
                    args.push(v);
                    children.push(t);
                }
                let out = J::from(sum);
                (
                    out.clone(),
                    TraceNode::with_children("add", None, args, children, out),
                )
            }
            Concat(parts, delim) => {
                let mut s = String::new();
                let mut first = true;
                let mut children = vec![];
                let mut args = vec![];
                for e in parts {
                    let (v, t) = self.eval(e);
                    let piece = to_string(&v).unwrap_or_default();
                    if !first {
                        s.push_str(delim);
                    }
                    s.push_str(&piece);
                    first = false;
                    args.push(J::String(piece));
                    children.push(t);
                }
                let out = J::String(s);
                (
                    out.clone(),
                    TraceNode::with_children("concat", None, args, children, out),
                )
            }
            Coalesce(cands) => {
                let mut children = vec![];
                let mut args = vec![];
                for e in cands {
                    let (v, t) = self.eval(e);
                    args.push(v.clone());
                    children.push(t);
                    if !v.is_null() {
                        return (
                            v.clone(),
                            TraceNode::with_children(
                                "coalesce",
                                Some("first non-null".to_string()),
                                args,
                                children,
                                v,
                            ),
                        );
                    }
                }
                (
                    J::Null,
                    TraceNode::with_children(
                        "coalesce",
                        Some("all null".to_string()),
                        args,
                        children,
                        J::Null,
                    ),
                )
            }
        }
    }

    /// Evaluate a named derived attribute (top-level helper).
    fn compute(&mut self, key: &'a str) -> (J, TraceNode) {
        self.get_attr(key)
    }
}

/// ---------- Utilities ----------

fn is_truthy(v: &J) -> bool {
    match v {
        J::Bool(b) => *b,
        J::Null => false,
        J::Number(n) => n.as_f64().map(|x| x != 0.0).unwrap_or(false),
        J::String(s) => !s.is_empty(),
        J::Array(a) => !a.is_empty(),
        J::Object(o) => !o.is_empty(),
    }
}

fn to_f64(v: &J) -> Option<f64> {
    match v {
        J::Number(n) => n.as_f64(),
        J::String(s) => s.parse::<f64>().ok(),
        J::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn to_string(v: &J) -> Option<String> {
    match v {
        J::String(s) => Some(s.clone()),
        J::Number(n) => Some(n.to_string()),
        J::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn eq_json(a: &J, b: &J) -> bool {
    a == b
}

/// ---------- Example: rules for KYC onboarding ----------
/// - country gating for national id (ignore US SSN if country == UK, etc.)
/// - risk score computed from multiple inputs
/// - kyc level derived from risk score

fn main() {
    // Inputs (0..n). Some may be missing (treated as null).
    let inputs: HashMap<&str, J> = HashMap::from([
        ("country", json!("UK")),
        ("ssn", json!("123-45-6789")), // should be ignored for UK
        ("nino", json!("QQ123456A")),  // used when country == UK
        ("pep", json!(true)),          // politically exposed person
        ("txn_count_30d", json!(120)), // activity
    ]);

    // Derived attributes defined in Rust (DSL).
    let mut derived: HashMap<&str, Expr> = HashMap::new();

    // national_id_norm: if country == "US" -> ssn; else if "UK" -> nino; else null
    derived.insert(
        "national_id_norm",
        Expr::If {
            cond: Box::new(Expr::Eq(
                Box::new(Expr::Attr("country")),
                Box::new(Expr::Const(json!("US"))),
            )),
            then_br: Box::new(Expr::Attr("ssn")),
            else_br: Box::new(Expr::If {
                cond: Box::new(Expr::Eq(
                    Box::new(Expr::Attr("country")),
                    Box::new(Expr::Const(json!("UK"))),
                )),
                then_br: Box::new(Expr::Attr("nino")),
                else_br: Box::new(Expr::Const(J::Null)),
            }),
        },
    );

    // risk_score: base 0
    // +3 if PEP
    // +2 if txn_count_30d > 100
    derived.insert(
        "risk_score",
        Expr::Add(vec![
            Expr::If {
                cond: Box::new(Expr::Attr("pep")),
                then_br: Box::new(Expr::Const(json!(3))),
                else_br: Box::new(Expr::Const(json!(0))),
            },
            Expr::If {
                cond: Box::new(Expr::Gt(
                    Box::new(Expr::Attr("txn_count_30d")),
                    Box::new(Expr::Const(json!(100))),
                )),
                then_br: Box::new(Expr::Const(json!(2))),
                else_br: Box::new(Expr::Const(json!(0))),
            },
        ]),
    );

    // kyc_level: Enhanced if risk_score >= 5, else Standard
    derived.insert(
        "kyc_level",
        Expr::If {
            cond: Box::new(Expr::Ge(
                Box::new(Expr::Attr("risk_score")),
                Box::new(Expr::Const(json!(5))),
            )),
            then_br: Box::new(Expr::Const(json!("Enhanced Due Diligence"))),
            else_br: Box::new(Expr::Const(json!("Standard Due Diligence"))),
        },
    );

    let mut eng = Engine::new(inputs, derived);

    // Compute and show with explanations
    for key in ["national_id_norm", "risk_score", "kyc_level"] {
        let (value, trace) = eng.compute(key);
        println!("=== {key} ===");
        println!("value: {}", serde_json::to_string_pretty(&value).unwrap());
        println!("trace: {}", serde_json::to_string_pretty(&trace).unwrap());
        println!();
    }
}
