use ast_grep_core::{Matcher, Pattern, matcher::KindMatcher};
use ast_grep_language::{LanguageExt, Rust};
use nantar_bridge::{BR_V1_MAX_OUTPUT, Engine, Error, Result};
use serde_json::json;

pub fn open(config: &[u8]) -> Result<Box<dyn Engine>> {
    let spec =
        str::from_utf8(config).map_err(|_| Error::config("expected a UTF-8 Rust pattern"))?;
    let spec = if spec.is_empty() {
        "kind:function_item"
    } else {
        spec
    };
    if let Some(name) = spec.strip_prefix("kind:") {
        let matcher = KindMatcher::try_new(name, Rust).map_err(|e| Error::config(e.to_string()))?;
        return Ok(search(matcher));
    }
    let matcher = Pattern::try_new(spec, Rust).map_err(|e| Error::config(e.to_string()))?;
    if matcher.has_error() {
        return Err(Error::config("invalid Rust pattern"));
    }
    Ok(search(matcher))
}

fn search(matcher: impl Matcher + Send + 'static) -> Box<dyn Engine> {
    Box::new(move |input: &[u8]| {
        let text = str::from_utf8(input).map_err(|_| Error::input("rust-ast requires UTF-8"))?;
        let tree = Rust.ast_grep(text);
        let root = tree.root();
        let mut bytes = vec![b'['];
        for node in root.find_all(&matcher) {
            let range = node.range();
            let (line, column) = node.start_pos().byte_point();
            if bytes.len() > 1 {
                bytes.push(b',');
            }
            let item = json!({
                "kind": node.kind(),
                "name": node.field("name").map(|n| n.text().into_owned()),
                "line": line + 1, "byte_column": column,
                "start": range.start, "end": range.end, "text": node.text()
            });
            serde_json::to_writer(&mut bytes, &item).map_err(|e| Error::input(e.to_string()))?;
            if bytes.len() >= BR_V1_MAX_OUTPUT as usize {
                return Err(Error::limit());
            }
        }
        bytes.push(b']');
        Ok(bytes)
    })
}
