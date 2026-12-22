//! Short ways to write saved projects in tests, for this crate and the ones that run projects.
//! Built for tests, and for other crates' tests with the `test-fixtures` feature.

/// One saved block, from the insides of its `fields` and `inputs`.
pub fn block(kind: &str, id: &str, fields: &str, inputs: &str) -> String {
    format!(r#"{{"type":"{kind}","id":"{id}","fields":{{{fields}}},"inputs":{{{inputs}}}}}"#)
}

/// A slot holding a number.
pub fn number(slot: &str, number: f64) -> String {
    format!(
        r#""{slot}":{{"shadow":{{"type":"zonk_number","id":"n","fields":{{"NUM":{number}}}}}}}"#
    )
}

/// Any slot filled with another block.
pub fn slot(name: &str, inside: &str) -> String {
    format!(r#""{name}":{{"block":{inside}}}"#)
}

/// A block with others below it. `top` is a whole block, as [`block`] makes.
pub fn with_next(top: &str, below: &[String]) -> String {
    match (below.split_first(), top.strip_suffix('}')) {
        (Some((next, rest)), Some(open)) => {
            format!(r#"{open},"next":{{"block":{}}}}}"#, with_next(next, rest))
        }
        _ => top.to_owned(),
    }
}

/// A "when started" stack, with the ID `top`, and these blocks under it.
pub fn when_started(blocks: &[String]) -> String {
    when_started_as("top", blocks)
}

/// A "when started" stack with this ID, for a project with more than one.
pub fn when_started_as(id: &str, blocks: &[String]) -> String {
    with_next(&block("zonk_when_started", id, "", ""), blocks)
}

/// A saved project with these stacks.
pub fn project(stacks: &[String]) -> String {
    format!(r#"{{"blocks":{{"blocks":[{}]}}}}"#, stacks.join(","))
}

/// A saved project with one "when started" stack, and this block, with any below it, under it.
pub fn started(below: &str) -> String {
    project(&[when_started(&[below.to_owned()])])
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::*;

    fn parsed(text: &str) -> Json {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn blocks_stack_one_below_the_other() {
        let light = block("zonk_light", "l", r#""ON":true"#, &number("TIMES", 2.0));
        let wait = block("zonk_wait", "w", "", &slot("SECONDS", &light));
        let stack = with_next(&light, &[wait.clone(), light.clone()]);
        let stack = parsed(&stack);
        assert_eq!(stack["id"], "l");
        assert_eq!(stack["fields"], json!({ "ON": true }));
        assert_eq!(stack["inputs"]["TIMES"]["shadow"]["fields"]["NUM"], 2.0);
        assert_eq!(stack["next"]["block"]["id"], "w");
        assert_eq!(
            stack["next"]["block"]["inputs"]["SECONDS"]["block"]["id"],
            "l"
        );
        assert_eq!(stack["next"]["block"]["next"]["block"]["id"], "l");
        assert_eq!(with_next(&light, &[]), light);
    }

    #[test]
    fn a_project_has_its_stacks_in_order() {
        let one = parsed(&project(&[
            when_started(&[]),
            when_started_as("other", &[]),
        ]));
        let stacks = &one["blocks"]["blocks"];
        assert_eq!(stacks[0]["type"], "zonk_when_started");
        assert_eq!(stacks[0]["id"], "top");
        assert_eq!(stacks[1]["id"], "other");
        let light = block("zonk_light", "l", "", "");
        let started = parsed(&started(&light));
        assert_eq!(
            started["blocks"]["blocks"][0]["next"]["block"]["type"],
            "zonk_light"
        );
    }
}
