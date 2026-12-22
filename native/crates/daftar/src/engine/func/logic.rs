//! Conditions, LET and LAMBDA, and questions about values.
use super::super::eval::{Args, Array, Cx, R, V};
use super::super::parse::Expr;
use super::super::value::*;
use super::{errors, functions, lazy, Func, Lift::All, Lift::None as Whole};
use std::rc::Rc;

/// The value of a branch, where an empty slot reads as zero.
fn branch(cx: &Cx, e: Option<&Expr>, other: Value) -> V {
    match e {
        None => other.into(),
        Some(Expr::Missing) => 0f64.into(),
        Some(e) => cx.eval(e),
    }
}
fn bools(cx: &Cx, a: Args) -> Result<Vec<bool>, Error> {
    let mut out = vec![];
    for x in a.0 {
        let list = match x {
            V::Missing => continue,
            V::Ref(_) | V::Arr(_) => super::stat::values(cx, std::slice::from_ref(x)),
            x => {
                out.push(cx.scalar(x).to_bool()?);
                continue;
            }
        };
        for v in list {
            match v {
                Value::Bool(b) => out.push(b),
                Value::Num(n) => out.push(n != 0.),
                Value::Err(e) => return Err(e),
                _ => {}
            }
        }
    }
    if out.is_empty() {
        return Err(Error::Value);
    }
    Ok(out)
}
fn lambda(v: &V) -> Result<&Rc<super::super::eval::Lambda>, Error> {
    match v {
        V::Fn(f) => Ok(f),
        _ => Err(Error::Value),
    }
}
fn is(cx: &Cx, a: Args, f: fn(&Value) -> bool) -> R {
    Ok(f(&a.value(cx, 0)).into())
}

pub const LAZY: &[Func] = &[
    lazy("IF", 2, 3, |c, a| {
        let cond = c.eval(&a[0]);
        if cond.is_multi() {
            let (t, f) = (
                branch(c, a.get(1), true.into()),
                branch(c, a.get(2), false.into()),
            );
            return Ok(c.zip(&[cond, t, f], |v| match v[0].to_bool() {
                Ok(b) => v[if b { 1 } else { 2 }].clone(),
                Err(e) => e.into(),
            }));
        }
        Ok(if c.scalar(&cond).to_bool()? {
            branch(c, a.get(1), true.into())
        } else {
            branch(c, a.get(2), false.into())
        })
    }),
    lazy("IFS", 2, 254, |c, a| {
        for p in a.as_chunks::<2>().0 {
            if c.scalar(&c.eval(&p[0])).to_bool()? {
                return Ok(c.eval(&p[1]));
            }
        }
        Err(Error::Na)
    }),
    lazy("IFERROR", 2, 2, |c, a| {
        let v = c.eval(&a[0]);
        if v.is_multi() {
            if !c.array(&v).data.iter().any(|x| x.error().is_some()) {
                return Ok(v);
            }
            return Ok(c.zip(&[v, c.eval(&a[1])], |x| {
                if x[0].error().is_some() {
                    x[1].clone()
                } else {
                    x[0].clone()
                }
            }));
        }
        Ok(if c.scalar(&v).error().is_some() {
            c.eval(&a[1])
        } else {
            v
        })
    }),
    lazy("IFNA", 2, 2, |c, a| {
        let v = c.eval(&a[0]);
        if v.is_multi() {
            return Ok(c.zip(&[v, c.eval(&a[1])], |x| {
                if x[0].error() == Some(Error::Na) {
                    x[1].clone()
                } else {
                    x[0].clone()
                }
            }));
        }
        Ok(if c.scalar(&v).error() == Some(Error::Na) {
            c.eval(&a[1])
        } else {
            v
        })
    }),
    lazy("SWITCH", 3, 254, |c, a| {
        let v = c.scalar(&c.eval(&a[0]));
        if let Some(e) = v.error() {
            return Err(e);
        }
        let (pairs, rest) = a[1..].as_chunks::<2>();
        for p in pairs {
            let k = c.scalar(&c.eval(&p[0]));
            if k.same_type(&v) && compare(&k, &v).is_eq() {
                return Ok(c.eval(&p[1]));
            }
        }
        rest.first().map(|e| c.eval(e)).ok_or(Error::Na)
    }),
    lazy("CHOOSE", 2, 255, |c, a| {
        let i = c.scalar(&c.eval(&a[0])).to_num()?.trunc();
        if i < 1. || i >= a.len() as f64 {
            return Err(Error::Value);
        }
        Ok(c.eval(&a[i as usize]))
    }),
    lazy("LET", 3, 253, |c, a| c.let_in(a)),
    lazy("LAMBDA", 1, 254, |c, a| c.lambda(a)),
    errors("ISBLANK", 1, 1, All, |c, a| is(c, a, Value::is_empty)),
    errors("ISNUMBER", 1, 1, All, |c, a| {
        is(c, a, |v| matches!(v, Value::Num(_)))
    }),
    errors("ISTEXT", 1, 1, All, |c, a| {
        is(c, a, |v| matches!(v, Value::Text(_)))
    }),
    errors("ISNONTEXT", 1, 1, All, |c, a| {
        is(c, a, |v| !matches!(v, Value::Text(_)))
    }),
    errors("ISLOGICAL", 1, 1, All, |c, a| {
        is(c, a, |v| matches!(v, Value::Bool(_)))
    }),
    errors("ISERROR", 1, 1, All, |c, a| {
        is(c, a, |v| v.error().is_some())
    }),
    errors("ISERR", 1, 1, All, |c, a| {
        is(c, a, |v| v.error().is_some_and(|e| e != Error::Na))
    }),
    errors("ISNA", 1, 1, All, |c, a| {
        is(c, a, |v| v.error() == Some(Error::Na))
    }),
    errors("N", 1, 1, All, |c, a| {
        Ok(match a.value(c, 0) {
            Value::Num(n) => n,
            Value::Bool(b) => b as u8 as f64,
            Value::Err(e) => return Err(e),
            _ => 0.,
        }
        .into())
    }),
    errors("TYPE", 1, 1, Whole, |c, a| {
        if a.get(0).is_multi() {
            return Ok(64f64.into());
        }
        Ok(match a.value(c, 0) {
            Value::Text(_) => 2f64,
            Value::Bool(_) => 4.,
            Value::Err(_) => 16.,
            _ => 1.,
        }
        .into())
    }),
    errors("ERROR.TYPE", 1, 1, All, |c, a| {
        let n = match a.value(c, 0).error().ok_or(Error::Na)? {
            Error::Null => 1f64,
            Error::Div0 => 2.,
            Error::Value => 3.,
            Error::Ref => 4.,
            Error::Name => 5.,
            Error::Num => 6.,
            Error::Na => 7.,
            Error::Spill => 9.,
            Error::Calc => 14.,
            Error::Circ => return Err(Error::Na),
        };
        Ok(n.into())
    }),
];

functions! {
    "AND" (1, 255) Whole => |c, a| Ok(bools(c, a)?.into_iter().all(|b| b).into());
    "OR" (1, 255) Whole => |c, a| Ok(bools(c, a)?.into_iter().any(|b| b).into());
    "XOR" (1, 255) Whole => |c, a| Ok((bools(c, a)?.into_iter().filter(|b| *b).count() % 2 == 1).into());
    "NOT" (1, 1) All => |c, a| Ok((!a.flag(c, 0)?).into());
    "TRUE" (0, 0) Whole => |_, _| Ok(true.into());
    "FALSE" (0, 0) Whole => |_, _| Ok(false.into());
    "NA" (0, 0) Whole => |_, _| Err(Error::Na);
    "ISEVEN" (1, 1) All => |c, a| Ok((a.num(c, 0)?.abs().floor() % 2. == 0.).into());
    "ISODD" (1, 1) All => |c, a| Ok((a.num(c, 0)?.abs().floor() % 2. == 1.).into());
    "INFO" (1, 1) All => |c, a| match a.text(c, 0)?.to_lowercase().as_str() {
        "system" => Ok("pcdos".into()),
        "osversion" => Ok("Warraq".into()),
        "recalc" => Ok("Automatic".into()),
        _ => Err(Error::Value),
    };
    "MAP" (2, 9) Whole => |c, a| {
        let (f, lists) = a.0.split_last().ok_or(Error::Value)?;
        let (f, lists) = (lambda(f)?, lists.iter().map(|x| c.array(x)).collect::<Vec<_>>());
        let (rows, cols) = (lists[0].rows, lists[0].cols);
        Ok(Array::build(rows, cols, |r, k| c.scalar(&c.apply(f, lists.iter().map(|l| V::Val(l.spread(r, k))).collect()))).into())
    };
    "REDUCE" (3, 3) Whole => |c, a| {
        let f = lambda(a.get(2))?;
        Ok(c.array(a.get(1)).data.iter().fold(a.get(0).clone(), |acc, v| c.apply(f, vec![acc, V::Val(v.clone())])))
    };
    "SCAN" (3, 3) Whole => |c, a| {
        let f = lambda(a.get(2))?;
        let x = c.array(a.get(1));
        let mut acc = a.get(0).clone();
        Ok(Array::build(x.rows, x.cols, |r, k| { acc = c.apply(f, vec![acc.clone(), V::Val(x.get(r, k).clone())]); c.scalar(&acc) }).into())
    };
    "BYROW" (2, 2) Whole => |c, a| {
        let (x, f) = (c.array(a.get(0)), lambda(a.get(1))?);
        Ok(Array::build(x.rows, 1, |r, _| c.scalar(&c.apply(f, vec![Array::build(1, x.cols, |_, k| x.get(r, k).clone()).into()]))).into())
    };
    "BYCOL" (2, 2) Whole => |c, a| {
        let (x, f) = (c.array(a.get(0)), lambda(a.get(1))?);
        Ok(Array::build(1, x.cols, |_, k| c.scalar(&c.apply(f, vec![Array::build(x.rows, 1, |r, _| x.get(r, k).clone()).into()]))).into())
    };
    "MAKEARRAY" (3, 3) Whole => |c, a| {
        let (r, k, f) = (a.num(c, 0)?.trunc(), a.num(c, 1)?.trunc(), lambda(a.get(2))?);
        if r < 1. || k < 1. || r * k > 1e6 { return Err(Error::Value); }
        Ok(Array::build(r as u32, k as u32, |i, j| c.scalar(&c.apply(f, vec![(i as f64 + 1.).into(), (j as f64 + 1.).into()]))).into())
    };
}
