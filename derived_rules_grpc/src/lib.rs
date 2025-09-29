
pub mod pb {
    tonic::include_proto!("engine.v1");
}

use chrono::{DateTime, Utc};
use regex::Regex;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("cycle detected at: {0}")] Cycle(String),
    #[error("missing attribute: {0}")] Missing(String),
    #[error("invalid operation: {0}")] Invalid(String),
    #[error("parse error: {0}")] Parse(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "t", content = "v")]
pub enum V {
    Null,
    Str(String),
    Num(Decimal),
    Bool(bool),
    DateTime(DateTime<Utc>),
    Currency { amount: Decimal, ccy: String },
    Obj(HashMap<String, V>),
    Arr(Vec<V>),
}

impl V {
    fn truthy(&self) -> bool {
        match self {
            V::Bool(b) => *b,
            V::Null => false,
            V::Num(n) => *n != Decimal::ZERO,
            V::Str(s) => !s.is_empty(),
            V::Arr(a) => !a.is_empty(),
            V::Obj(o) => !o.is_empty(),
            V::DateTime(_) | V::Currency { .. } => true,
        }
    }
    fn as_decimal(&self) -> Option<Decimal> {
        match self {
            V::Num(n) => Some(*n),
            V::Str(s) => s.parse::<Decimal>().ok(),
            V::Bool(b) => Some(if *b { Decimal::ONE } else { Decimal::ZERO }),
            _ => None,
        }
    }
    fn as_string(&self) -> Option<String> {
        match self {
            V::Str(s) => Some(s.clone()),
            V::Num(n) => Some(n.to_string()),
            V::Bool(b) => Some(b.to_string()),
            V::DateTime(dt) => Some(dt.to_rfc3339()),
            V::Currency { amount, ccy } => Some(format!("{amount} {ccy}")),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "op")]
pub enum Expr {
    #[serde(rename = "const")] Const { value: V },
    #[serde(rename = "attr")] Attr { key: String },
    #[serde(rename = "if")] If { cond: Box<Expr>, then: Box<Expr>, els: Box<Expr> },

    #[serde(rename = "eq")] Eq { left: Box<Expr>, right: Box<Expr> },
    #[serde(rename = "gt")] Gt { left: Box<Expr>, right: Box<Expr> },
    #[serde(rename = "ge")] Ge { left: Box<Expr>, right: Box<Expr> },
    #[serde(rename = "and")] And { exprs: Vec<Expr> },
    #[serde(rename = "or")] Or { exprs: Vec<Expr> },
    #[serde(rename = "not")] Not { expr: Box<Expr> },

    #[serde(rename = "add")] Add { exprs: Vec<Expr> },
    #[serde(rename = "concat")] Concat { exprs: Vec<Expr>, delim: Option<String> },
    #[serde(rename = "coalesce")] Coalesce { exprs: Vec<Expr> },

    #[serde(rename = "lower")] Lower { expr: Box<Expr> },
    #[serde(rename = "upper")] Upper { expr: Box<Expr> },
    #[serde(rename = "regex_replace")] RegexReplace { expr: Box<Expr>, pattern: String, with: String },

    #[serde(rename = "match")] Match { on: Box<Expr>, cases: HashMap<String, Expr>, default: Option<Box<Expr>> },

    #[serde(rename = "round")] Round { expr: Box<Expr>, places: i32 },
    #[serde(rename = "to_number")] ToNumber { expr: Box<Expr> },
    #[serde(rename = "to_string")] ToString { expr: Box<Expr> },
}

#[derive(Debug, Clone, Serialize)]
pub struct TraceNode {
    pub op: String, pub note: Option<String>, pub args: Vec<V>, pub children: Vec<TraceNode>, pub result: V,
}

pub struct Engine {
    pub inputs: HashMap<String, V>,
    pub derived: HashMap<String, Expr>,
    cache: HashMap<String, (V, TraceNode)>,
    stack: Vec<String>,
}

impl Engine {
    pub fn new(inputs: HashMap<String, V>, derived: HashMap<String, Expr>) -> Self {
        Self { inputs, derived, cache: HashMap::new(), stack: vec![] }
    }
    pub fn compute(&mut self, key: &str) -> Result<(V, TraceNode), EngineError> { self.get_attr(key) }

    fn get_attr(&mut self, key: &str) -> Result<(V, TraceNode), EngineError> {
        if let Some(v) = self.inputs.get(key) {
            return Ok((v.clone(), TraceNode{op:"attr".into(), note:Some(format!("input:{key}")), args:vec![], children:vec![], result:v.clone()}));
        }
        if let Some((v,t)) = self.cache.get(key) { return Ok((v.clone(), t.clone())); }
        let expr = self.derived.get(key).cloned().ok_or_else(|| EngineError::Missing(key.to_string()))?;
        if self.stack.contains(&key.to_string()) { return Err(EngineError::Cycle(key.to_string())); }
        self.stack.push(key.to_string());
        let (v, tr) = self.eval(&expr)?;
        self.stack.pop();
        self.cache.insert(key.to_string(), (v.clone(), tr.clone()));
        Ok((v, tr))
    }

    fn eval(&mut self, e: &Expr) -> Result<(V, TraceNode), EngineError> {
        use Expr::*;
        Ok(match e {
            Const{value} => (value.clone(), leaf("const", None, vec![], value.clone())),
            Attr{key} => self.get_attr(key)?,

            If{cond, then, els} => {
                let (cv, ct) = self.eval(cond)?;
                let truthy = cv.truthy();
                let (bv, bt) = if truthy { self.eval(then)? } else { self.eval(els)? };
                (bv.clone(), with_children("if", Some(format!("cond={truthy}")), vec![cv], vec![ct, bt.clone()], bv))
            }

            Eq{left,right} => cmp_op(self, "eq", left, right, |l,r| l == r)?,
            Gt{left,right} => num_cmp(self, "gt", left, right, |l,r| l > r)?,
            Ge{left,right} => num_cmp(self, "ge", left, right, |l,r| l >= r)?,

            And{exprs} => logical(self, "and", exprs, true, |acc, v| acc && v.truthy())?,
            Or{exprs} => logical(self, "or", exprs, false, |acc, v| acc || v.truthy())?,
            Not{expr} => {
                let (v,t) = self.eval(expr)?;
                let out = V::Bool(!v.truthy());
                (out.clone(), with_children("not", None, vec![v], vec![t], out))
            }

            Add{exprs} => {
                let mut sum = Decimal::ZERO; let mut children = vec![]; let mut args = vec![];
                for ex in exprs {
                    let (v,t) = self.eval(ex)?; sum += v.as_decimal().unwrap_or(Decimal::ZERO); args.push(v); children.push(t);
                }
                let out = V::Num(sum); (out.clone(), with_children("add", None, args, children, out))
            }

            Concat{exprs, delim} => {
                let d = delim.clone().unwrap_or_default();
                let mut parts = vec![]; let mut children = vec![]; let mut args = vec![];
                for ex in exprs {
                    let (v,t) = self.eval(ex)?; args.push(v.clone()); parts.push(v.as_string().unwrap_or_default()); children.push(t);
                }
                let out = V::Str(parts.join(&d)); (out.clone(), with_children("concat", None, args, children, out))
            }

            Coalesce{exprs} => {
                let mut children = vec![]; let mut args = vec![];
                for ex in exprs {
                    let (v,t) = self.eval(ex)?; args.push(v.clone()); children.push(t);
                    if !matches!(v, V::Null) {
                        let out = v.clone();
                        return Ok((out.clone(), with_children("coalesce", Some("first non-null".into()), args, children, out)));
                    }
                }
                (V::Null, with_children("coalesce", Some("all null".into()), args, children, V::Null))
            }

            Lower{expr} => str_unary(self, "lower", expr, |s| s.to_lowercase())?,
            Upper{expr} => str_unary(self, "upper", expr, |s| s.to_uppercase())?,

            RegexReplace{expr, pattern, with} => {
                let (v,t) = self.eval(expr)?;
                let s = v.as_string().unwrap_or_default();
                let re = Regex::new(pattern).map_err(|e| EngineError::Parse(e.to_string()))?;
                let out = V::Str(re.replace_all(&s, with.as_str()).to_string());
                (out.clone(), with_children("regex_replace", None, vec![V::Str(s)], vec![t], out))
            }

            Match{on, cases, default} => {
                let (v, t) = self.eval(on)?;
                let key = v.as_string().unwrap_or_default();
                if let Some(ex) = cases.get(&key) {
                    let (ov, ot) = self.eval(ex)?;
                    (ov.clone(), with_children("match", Some(format!("case={key}")), vec![v], vec![t, ot], ov))
                } else if let Some(def) = default {
                    let (ov, ot) = self.eval(def)?;
                    (ov.clone(), with_children("match", Some("default".into()), vec![v], vec![t, ot], ov))
                } else {
                    (V::Null, with_children("match", Some("no case".into()), vec![v], vec![t], V::Null))
                }
            }

            Round{expr, places} => {
                let (v,t) = self.eval(expr)?;
                let n = v.as_decimal().unwrap_or(Decimal::ZERO);
                let out = V::Num(n.round_dp_with_strategy((*places).try_into().unwrap_or(0), rust_decimal::RoundingStrategy::MidpointAwayFromZero));
                (out.clone(), with_children("round", Some(format!("places={}", places)), vec![V::Num(n)], vec![t], out))
            }

            ToNumber{expr} => {
                let (v,t) = self.eval(expr)?;
                let out = V::Num(v.as_decimal().unwrap_or(Decimal::ZERO));
                (out.clone(), with_children("to_number", None, vec![v], vec![t], out))
            }

            ToString{expr} => {
                let (v,t) = self.eval(expr)?;
                let out = V::Str(v.as_string().unwrap_or_default());
                (out.clone(), with_children("to_string", None, vec![v], vec![t], out))
            }
        })
    }
}

fn leaf(op:&str, note:Option<String>, args:Vec<V>, result:V) -> TraceNode {
    TraceNode{ op: op.into(), note, args, children: vec![], result }
}
fn with_children(op:&str, note:Option<String>, args:Vec<V>, children:Vec<TraceNode>, result:V) -> TraceNode {
    TraceNode{ op: op.into(), note, args, children, result }
}

fn cmp_op(engine: &mut Engine, name:&str, l:&Expr, r:&Expr, f: impl Fn(&V,&V)->bool) -> Result<(V,TraceNode),EngineError> {
    let (lv, lt) = engine.eval(l)?; let (rv, rt) = engine.eval(r)?;
    let out = V::Bool(f(&lv,&rv));
    Ok((out.clone(), with_children(name, None, vec![lv, rv], vec![lt, rt], out)))
}
fn num_cmp(engine: &mut Engine, name:&str, l:&Expr, r:&Expr, f: impl Fn(Decimal,Decimal)->bool) -> Result<(V,TraceNode),EngineError> {
    let (lv, lt) = engine.eval(l)?; let (rv, rt) = engine.eval(r)?;
    let out = V::Bool(lv.as_decimal().zip(rv.as_decimal()).map(|(a,b)| f(a,b)).unwrap_or(false));
    Ok((out.clone(), with_children(name, None, vec![lv, rv], vec![lt, rt], out)))
}
fn logical(engine: &mut Engine, name:&str, exprs:&[Expr], seed:bool, step: impl Fn(bool,&V)->bool) -> Result<(V,TraceNode),EngineError> {
    let mut acc = seed; let mut args = vec![]; let mut children = vec![];
    for ex in exprs { let (v,t) = engine.eval(ex)?; acc = step(acc, &v); args.push(v); children.push(t); }
    let out = V::Bool(acc);
    Ok((out.clone(), with_children(name, None, args, children, out)))
}
fn str_unary(engine:&mut Engine, name:&str, expr:&Expr, f: impl Fn(String)->String) -> Result<(V,TraceNode),EngineError> {
    let (v,t) = engine.eval(expr)?; let s = v.as_string().unwrap_or_default(); let out = V::Str(f(s.clone()));
    Ok((out.clone(), with_children(name, None, vec![V::Str(s)], vec![t], out)))
}

/// ---------- gRPC server glue ----------
use pb::{ComputeRequest, ComputeResult, Value as PbValue, TraceNode as PbTrace, Inputs as PbInputs};
use tonic::{Request, Response, Status};

pub struct RuleEngineSvc;

#[tonic::async_trait]
impl pb::rule_engine_server::RuleEngine for RuleEngineSvc {
    async fn compute(&self, req: Request<ComputeRequest>) -> Result<Response<ComputeResult>, Status> {
        let r = req.into_inner();

        let derived_map: HashMap<String, Expr> = if !r.rules_yaml.is_empty() {
            serde_yaml::from_str(&r.rules_yaml).map_err(|e| Status::invalid_argument(format!("yaml parse: {e}")))?
        } else if !r.rules_json.is_empty() {
            serde_json::from_str(&r.rules_json).map_err(|e| Status::invalid_argument(format!("json parse: {e}")))?
        } else { HashMap::new() };

        let mut inputs: HashMap<String, V> = HashMap::new();
        if let Some(PbInputs{items}) = r.inputs {
            for (k, pv) in items {
                inputs.insert(k, from_pb_value(pv));
            }
        }

        let mut eng = Engine::new(inputs, derived_map);
        let mut values = std::collections::HashMap::new();
        let mut traces = std::collections::HashMap::new();
        let mut errors = vec![];

        if let Some(ts) = r.targets {
            for key in ts.keys {
                match eng.compute(&key) {
                    Ok((v,t)) => { values.insert(key.clone(), to_pb_value(v)); traces.insert(key, to_pb_trace(t)); }
                    Err(e) => errors.push(e.to_string()),
                }
            }
        }

        Ok(Response::new(ComputeResult{ values, traces, errors }))
    }
}

fn from_pb_value(pv: PbValue) -> V {
    if !pv.currency.is_empty() {
        if let Some((a,c)) = pv.currency.split_once(' ') {
            if let Ok(d) = a.parse::<Decimal>() { return V::Currency{ amount:d, ccy:c.to_string() } }
        }
    }
    match pv.kind {
        Some(pb::value::Kind::S(s)) => V::Str(s),
        Some(pb::value::Kind::N(n)) => V::Num(Decimal::from_f64_retain(n).unwrap_or(Decimal::ZERO)),
        Some(pb::value::Kind::B(b)) => V::Bool(b),
        Some(pb::value::Kind::DatetimeIso(s)) => {
            let dt = chrono::DateTime::parse_from_rfc3339(&s).map(|o| o.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now());
            V::DateTime(dt)
        }
        None => V::Null,
    }
}

fn to_pb_value(v: V) -> PbValue {
    use pb::value::Kind;
    let mut currency = String::new();
    let kind = match v {
        V::Str(s) => Some(Kind::S(s)),
        V::Num(n) => Some(Kind::N(n.to_f64().unwrap_or(0.0))),
        V::Bool(b) => Some(Kind::B(b)),
        V::DateTime(dt) => Some(Kind::DatetimeIso(dt.to_rfc3339())),
        V::Currency{amount, ccy} => { currency = format!("{amount} {ccy}"); None }
        V::Null => None,
        V::Obj(o) => Some(Kind::S(serde_json::to_string(&o).unwrap_or_default())),
        V::Arr(a) => Some(Kind::S(serde_json::to_string(&a).unwrap_or_default())),
    };
    PbValue{ kind, currency }
}

fn to_pb_trace(t: TraceNode) -> PbTrace {
    PbTrace { op: t.op, note: t.note.unwrap_or_default(), args: t.args.into_iter().map(to_pb_value).collect(), children: t.children.into_iter().map(to_pb_trace).collect(), result: Some(to_pb_value(t.result)) }
}

pub mod engine_v1 { include!(concat!(env!("OUT_DIR"), "/engine.v1.rs")); }
