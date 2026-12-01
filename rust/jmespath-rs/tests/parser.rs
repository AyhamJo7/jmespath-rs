//! `tests/test_parser.py`, ported.

use jmespath_rs::port::api::{ErrorKind, MAX_SIZE, Options, ParsedResult, Parser, Value, loads};
use jmespath_rs::port::value::py_eq;

fn j(text: &str) -> Value {
    loads(text).unwrap()
}

fn parse(expression: &str) -> ParsedResult {
    Parser::new().parse(expression).unwrap()
}

fn assert_parsed_ast(expression: &str, expected: &str) {
    let parsed = parse(expression).parsed_value();
    assert!(py_eq(&parsed, &j(expected)), "{parsed:?}");
}

fn search(expression: &str, data: &str) -> Value {
    parse(expression).search(&j(data), None).unwrap()
}

fn assert_search(expression: &str, data: &str, expected: &str) {
    let got = search(expression, data);
    assert!(py_eq(&got, &j(expected)), "{expression}: {got:?}");
}

fn sorted_strings(v: &Value) -> Vec<String> {
    let Value::List(items) = v else {
        panic!("not a list: {v:?}")
    };
    let mut out: Vec<String> = items
        .iter()
        .map(|i| match i {
            Value::Str(s) => s.clone(),
            other => panic!("not a string: {other:?}"),
        })
        .collect();
    out.sort();
    out
}

// TestParser

#[test]
fn parse_empty_string_raises_exception() {
    assert_eq!(
        Parser::new().parse("").unwrap_err().kind,
        ErrorKind::EmptyExpressionError
    );
}

#[test]
fn field() {
    assert_parsed_ast(
        "foo",
        r#"{"type": "field", "children": [], "value": "foo"}"#,
    );
}

#[test]
fn dot_syntax() {
    assert_parsed_ast(
        "foo.bar",
        r#"{"type": "subexpression", "children": [
            {"type": "field", "children": [], "value": "foo"},
            {"type": "field", "children": [], "value": "bar"}]}"#,
    );
}

#[test]
fn multiple_dots() {
    assert_search(
        "foo.bar.baz",
        r#"{"foo": {"bar": {"baz": "correct"}}}"#,
        r#""correct""#,
    );
}

#[test]
fn index() {
    assert_search("foo[1]", r#"{"foo": ["zero", "one", "two"]}"#, r#""one""#);
}

#[test]
fn quoted_subexpression() {
    assert_parsed_ast(
        r#""foo"."bar""#,
        r#"{"type": "subexpression", "children": [
            {"type": "field", "children": [], "value": "foo"},
            {"type": "field", "children": [], "value": "bar"}]}"#,
    );
}

#[test]
fn wildcard() {
    assert_search(
        "foo[*]",
        r#"{"foo": ["zero", "one", "two"]}"#,
        r#"["zero", "one", "two"]"#,
    );
}

#[test]
fn wildcard_with_children() {
    assert_search(
        "foo[*].bar",
        r#"{"foo": [{"bar": "one"}, {"bar": "two"}]}"#,
        r#"["one", "two"]"#,
    );
}

#[test]
fn or_expression() {
    assert_search("foo || bar", r#"{"foo": "foo"}"#, r#""foo""#);
    assert_search("foo || bar", r#"{"bar": "bar"}"#, r#""bar""#);
    assert_search("foo || bar", r#"{"foo": "foo", "bar": "bar"}"#, r#""foo""#);
    assert_search("foo || bar", r#"{"bad": "bad"}"#, "null");
}

#[test]
fn complex_or_expression() {
    assert_search(
        "foo.foo || foo.bar",
        r#"{"foo": {"foo": "foo"}}"#,
        r#""foo""#,
    );
    assert_search(
        "foo.foo || foo.bar",
        r#"{"foo": {"bar": "bar"}}"#,
        r#""bar""#,
    );
    assert_search("foo.foo || foo.bar", r#"{"foo": {"baz": "baz"}}"#, "null");
}

#[test]
fn or_repr() {
    assert_parsed_ast(
        "foo || bar",
        r#"{"type": "or_expression", "children": [
            {"type": "field", "children": [], "value": "foo"},
            {"type": "field", "children": [], "value": "bar"}]}"#,
    );
}

#[test]
fn unicode_literals_escaped() {
    assert_parsed_ast(
        r#"`"✓"`"#,
        "{\"type\": \"literal\", \"value\": \"\u{2713}\", \"children\": []}",
    );
}

#[test]
fn multiselect() {
    assert_search(
        "foo.{bar: bar,baz: baz}",
        r#"{"foo": {"bar": "bar", "baz": "baz", "qux": "qux"}}"#,
        r#"{"bar": "bar", "baz": "baz"}"#,
    );
}

#[test]
fn multiselect_subexpressions() {
    assert_search(
        r#"foo.{"bar.baz": bar.baz, qux: qux}"#,
        r#"{"foo": {"bar": {"baz": "CORRECT"}, "qux": "qux"}}"#,
        r#"{"bar.baz": "CORRECT", "qux": "qux"}"#,
    );
}

#[test]
fn multiselect_with_all_quoted_keys() {
    assert_search(
        r#"foo.{"bar": bar.baz, "qux": qux}"#,
        r#"{"foo": {"bar": {"baz": "CORRECT"}, "qux": "qux"}}"#,
        r#"{"bar": "CORRECT", "qux": "qux"}"#,
    );
}

#[test]
fn function_call_with_and_statement() {
    assert_parsed_ast(
        "f(@ && @)",
        r#"{"children": [{"children": [{"children": [], "type": "current"},
                                       {"children": [], "type": "current"}],
                          "type": "and_expression"}],
            "type": "function_expression",
            "value": "f"}"#,
    );
}

// TestErrorMessages

fn assert_error_message(expression: &str, message: &str, kind: ErrorKind) {
    let error = Parser::new().parse(expression).unwrap_err();
    assert_eq!(error.kind, kind, "{}", error.message);
    assert_eq!(error.message, message);
}

#[test]
fn bad_parse() {
    assert!(Parser::new().parse("foo]baz").unwrap_err().is_parse_error());
}

#[test]
fn bad_parse_error_message() {
    assert_error_message(
        "foo]baz",
        "Unexpected token: ]: Parse error at column 3, token \"]\" (RBRACKET), for expression:\n\"foo]baz\"\n    ^",
        ErrorKind::ParseError,
    );
}

#[test]
fn bad_parse_error_message_with_multiselect() {
    assert_error_message(
        "foo.{bar: baz,bar: bar",
        "Invalid jmespath expression: Incomplete expression:\n\"foo.{bar: baz,bar: bar\"\n                       ^",
        ErrorKind::IncompleteExpressionError,
    );
}

#[test]
fn incomplete_expression_with_missing_paren() {
    assert_error_message(
        "length(@,",
        "Invalid jmespath expression: Incomplete expression:\n\"length(@,\"\n          ^",
        ErrorKind::IncompleteExpressionError,
    );
}

#[test]
fn bad_lexer_values() {
    assert_error_message(
        "foo.\"bar",
        "Bad jmespath expression: Unclosed \" delimiter:\nfoo.\"bar\n    ^",
        ErrorKind::LexerError,
    );
}

#[test]
fn bad_unicode_string() {
    let error = Parser::new().parse(r#""\uAZ12""#).unwrap_err();
    assert_eq!(error.kind, ErrorKind::LexerError);
    assert!(
        error
            .message
            .starts_with("Bad jmespath expression: Invalid \\uXXXX escape")
            && error.message.contains("\\uAZ12"),
        "{}",
        error.message
    );
}

// TestParserWildcards

const WILDCARD_DATA: &str = r#"{"foo": [
    {"bar": [{"baz": "one"}, {"baz": "two"}]},
    {"bar": [{"baz": "three"}, {"baz": "four"}, {"baz": "five"}]}]}"#;

#[test]
fn multiple_index_wildcards() {
    assert_search(
        "foo[*].bar[*].baz",
        WILDCARD_DATA,
        r#"[["one", "two"], ["three", "four", "five"]]"#,
    );
}

#[test]
fn wildcard_mix_with_indices() {
    assert_search("foo[*].bar[0].baz", WILDCARD_DATA, r#"["one", "three"]"#);
}

#[test]
fn wildcard_mix_last() {
    assert_search("foo[0].bar[*].baz", WILDCARD_DATA, r#"["one", "two"]"#);
}

#[test]
fn indices_out_of_bounds() {
    assert_search("foo[*].bar[2].baz", WILDCARD_DATA, r#"["five"]"#);
}

#[test]
fn root_indices() {
    assert_search("[0]", r#"["one", "two"]"#, r#""one""#);
}

#[test]
fn root_wildcard() {
    let data = r#"{"top1": {"foo": "bar"}, "top2": {"foo": "baz"}, "top3": {"notfoo": "notfoo"}}"#;
    assert_eq!(sorted_strings(&search("*.foo", data)), ["bar", "baz"]);
    assert_eq!(sorted_strings(&search("*.notfoo", data)), ["notfoo"]);
}

#[test]
fn only_wildcard() {
    let data = r#"{"foo": "a", "bar": "b", "baz": "c"}"#;
    assert_eq!(sorted_strings(&search("*", data)), ["a", "b", "c"]);
}

#[test]
fn escape_sequences() {
    assert_search(r#""foo\tbar""#, r#"{"foo\tbar": "baz"}"#, r#""baz""#);
    assert_search(r#""foo\nbar""#, r#"{"foo\nbar": "baz"}"#, r#""baz""#);
    assert_search(r#""foo\bbar""#, r#"{"foo\bbar": "baz"}"#, r#""baz""#);
    assert_search(r#""foo\fbar""#, r#"{"foo\fbar": "baz"}"#, r#""baz""#);
    assert_search(r#""foo\rbar""#, r#"{"foo\rbar": "baz"}"#, r#""baz""#);
}

#[test]
fn consecutive_escape_sequences() {
    assert_search(r#""foo\\nbar""#, r#"{"foo\\nbar": "baz"}"#, r#""baz""#);
    assert_search(
        r#""foo\n\t\rbar""#,
        r#"{"foo\n\t\rbar": "baz"}"#,
        r#""baz""#,
    );
}

#[test]
fn escape_sequence_at_end_of_string_not_allowed() {
    // `ValueError`: every JMESPath error is one.
    assert!(Parser::new().parse("foobar\\").is_err());
}

#[test]
fn wildcard_with_multiselect() {
    let data = r#"{"foo": {
        "one": {"a": {"c": "CORRECT", "d": "other"}, "b": {"c": "ALSOCORRECT", "d": "other"}},
        "two": {"a": {"c": "CORRECT", "d": "other"}, "c": {"c": "WRONG", "d": "other"}}}}"#;
    let Value::List(matched) = search("foo.*.{a: a, b: b}", data) else {
        panic!("not a list")
    };
    assert_eq!(matched.len(), 2);
    for m in matched.iter() {
        let Value::Dict(d) = m else {
            panic!("not a dict")
        };
        assert!(d.contains_key("a") && d.contains_key("b"));
    }
}

// TestMergedLists

const MERGED: &str = r#"{"foo": [
    [["one", "two"], ["three", "four"]],
    [["five", "six"], ["seven", "eight"]],
    [["nine"], ["ten"]]]}"#;

#[test]
fn merge_with_indices() {
    assert_search(
        "foo[][0]",
        MERGED,
        r#"["one", "three", "five", "seven", "nine", "ten"]"#,
    );
}

#[test]
fn trailing_merged_operator() {
    assert_search(
        "foo[]",
        MERGED,
        r#"[["one", "two"], ["three", "four"], ["five", "six"], ["seven", "eight"], ["nine"], ["ten"]]"#,
    );
}

// TestParserCaching

#[test]
fn compile_lots_of_expressions() {
    let p = Parser::new();
    let names: Vec<String> = (0..=MAX_SIZE).map(|i| format!("foo{i}")).collect();
    let compiled: Vec<Value> = names
        .iter()
        .map(|n| p.parse(n).unwrap().parsed_value())
        .collect();
    let compiled2: Vec<Value> = names
        .iter()
        .map(|n| p.parse(n).unwrap().parsed_value())
        .collect();
    assert_eq!(compiled.len(), compiled2.len());
    assert!(compiled.iter().zip(&compiled2).all(|(a, b)| py_eq(a, b)));
    assert!(Parser::cache_len() <= MAX_SIZE);
}

#[test]
fn cache_purge() {
    let p = Parser::new();
    let first = p.parse("foo").unwrap().parsed_value();
    let cached = p.parse("foo").unwrap().parsed_value();
    Parser::purge();
    assert_eq!(Parser::cache_len(), 0);
    let second = p.parse("foo").unwrap().parsed_value();
    assert!(py_eq(&first, &second));
    assert!(py_eq(&first, &cached));
}

#[test]
fn thread_safety_of_cache() {
    // 2000 three-letter expressions parsed by 10 threads at once, as the original does.
    let letters: Vec<char> = ('a'..='z').chain('A'..='Z').collect();
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let expressions: Vec<String> = (0..2000)
        .map(|_| {
            (0..3)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    letters[(seed % letters.len() as u64) as usize]
                })
                .collect()
        })
        .collect();
    let workers: Vec<_> = (0..10)
        .map(|_| {
            let expressions = expressions.clone();
            std::thread::spawn(move || {
                let p = Parser::new();
                expressions.iter().filter(|e| p.parse(e).is_err()).count()
            })
        })
        .collect();
    let errors: usize = workers.into_iter().map(|w| w.join().unwrap()).sum();
    assert_eq!(errors, 0);
}

// TestParserAddsExpressionAttribute

#[test]
fn expression_available_from_parser() {
    assert_eq!(parse("foo.bar").expression, "foo.bar");
}

// TestParsedResultAddsOptions

#[test]
fn can_have_ordered_dict() {
    let result = parse("{a: a, b: b, c: c}")
        .search(
            &j(r#"{"c": "c", "b": "b", "a": "a"}"#),
            Some(&Options::default()),
        )
        .unwrap();
    let Value::Dict(d) = result else {
        panic!("not a dict")
    };
    assert_eq!(d.keys().collect::<Vec<_>>(), ["a", "b", "c"]);
}

// TestRenderGraphvizFile

#[test]
fn dot_file_rendered() {
    assert_eq!(
        parse("foo").render_dot_file().unwrap(),
        "digraph AST {\nfield1 [label=\"field(foo)\"]\n}"
    );
}

#[test]
fn dot_file_subexpr() {
    assert_eq!(
        parse("foo.bar").render_dot_file().unwrap(),
        "digraph AST {\n\
         subexpression1 [label=\"subexpression()\"]\n  \
         subexpression1 -> field2\n\
         field2 [label=\"field(foo)\"]\n  \
         subexpression1 -> field3\n\
         field3 [label=\"field(bar)\"]\n}"
    );
}
