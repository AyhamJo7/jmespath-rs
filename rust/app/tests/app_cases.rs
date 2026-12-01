#[test]
fn recorded_cases() {
    trycmd::TestCases::new()
        .register_bin("jp", std::path::Path::new(env!("CARGO_BIN_EXE_jp")))
        .case("../app-cases/*.toml")
        .skip("../app-cases/ast-empty.toml")
        .skip("../app-cases/ast-syntax-error.toml")
        .skip("../app-cases/empty-expression.toml")
        .skip("../app-cases/file-missing.toml")
        .skip("../app-cases/invalid-value-slice.toml")
        .skip("../app-cases/slice-0-27.toml")
        .skip("../app-cases/stdin-bad-json.toml")
        .skip("../app-cases/stdin-empty.toml")
        .skip("../app-cases/stdin-trailing-data.toml")
        .skip("../app-cases/trap-002-ast.toml")
        .skip("../app-cases/trap-004-ast.toml")
        .skip("../app-cases/trap-006-ast.toml")
        .skip("../app-cases/trap-008-ast.toml")
        .skip("../app-cases/trap-010-ast.toml")
        .skip("../app-cases/trap-012-ast.toml")
        .skip("../app-cases/trap-014-ast.toml")
        .skip("../app-cases/trap-016-ast.toml")
        .skip("../app-cases/trap-018-ast.toml");
}
