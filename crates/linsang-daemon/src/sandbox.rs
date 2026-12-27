use crate::{err, Result};
use mlua::chunk::ChunkMode;
use mlua::{Lua, LuaSerdeExt, VmState};
use serde_json::Value;
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

const LIMIT: usize = 1024 * 1024;

pub fn eval(script: &str, input: &Value) -> Result<Value> {
    if script.len() > 256 * 1024 || serde_json::to_vec(input)?.len() > LIMIT {
        return Err(err("sandbox input too large"));
    }
    let lua = Lua::new();
    lua.set_memory_limit(16 * 1024 * 1024).map_err(err)?;
    let globals = lua.globals();
    for name in [
        "io",
        "os",
        "debug",
        "require",
        "package",
        "load",
        "loadfile",
        "loadstring",
        "dofile",
        "getfenv",
        "setfenv",
        "socket",
        "http",
        "net",
        "network",
        "pcall",
        "xpcall",
        "coroutine",
        "print",
        "warn",
    ] {
        globals.set(name, mlua::Value::Nil).map_err(err)?;
    }
    globals
        .set("input", lua.to_value(input).map_err(err)?)
        .map_err(err)?;
    lua.sandbox(true).map_err(err)?;
    let start = Instant::now();
    let steps = Cell::new(0usize);
    lua.set_interrupt(move |_| {
        let n = steps.get().saturating_add(1);
        steps.set(n);
        if n > 100_000 || start.elapsed() > Duration::from_millis(250) {
            return Err(mlua::Error::runtime("sandbox interrupt limit"));
        }
        Ok(VmState::Continue)
    });
    let output: mlua::Value = lua
        .load(script)
        .set_mode(ChunkMode::Text)
        .eval()
        .map_err(err)?;
    // Bound depth and repeated references before serde can expand a table DAG.
    let mut budget = LIMIT;
    check(&output, 0, &mut budget)?;
    let mut buf = vec![0; LIMIT];
    let mut writer = &mut buf[..];
    serde_json::to_writer(&mut writer, &output)?;
    let used = LIMIT.saturating_sub(writer.len());
    Ok(serde_json::from_slice(&buf[..used])?)
}
fn check(v: &mlua::Value, depth: usize, budget: &mut usize) -> Result<()> {
    let size = match v {
        mlua::Value::String(s) => s.as_bytes().len().saturating_add(2),
        mlua::Value::Number(n) if !n.is_finite() => return Err(err("nonfinite number")),
        mlua::Value::Buffer(_) => return Err(err("binary output")),
        _ => 2,
    };
    *budget = budget
        .checked_sub(size)
        .ok_or_else(|| err("sandbox output too large"))?;
    if let mlua::Value::Table(t) = v {
        if depth >= 48 {
            return Err(err("recursive or deep sandbox output"));
        }
        for pair in t.pairs::<mlua::Value, mlua::Value>() {
            let (k, v) = pair.map_err(err)?;
            check(&k, depth + 1, budget)?;
            check(&v, depth + 1, budget)?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn transform() {
        assert_eq!(
            eval("return {x=input.x+1}", &json!({"x":3})).unwrap(),
            json!({"x":4})
        )
    }
    #[test]
    fn globals() {
        assert_eq!(
            eval(
                "return io==nil and os==nil and socket==nil and require==nil",
                &Value::Null
            )
            .unwrap(),
            true
        )
    }
    #[test]
    fn runaway() {
        assert!(eval("while true do end", &Value::Null).is_err())
    }
    #[test]
    fn bomb() {
        assert!(eval("return string.rep('a', 20000000)", &Value::Null).is_err())
    }
    #[test]
    fn cycle() {
        assert!(eval("local a={} a.a=a return a", &Value::Null).is_err())
    }
}
