#[test]
fn test_edge_attr() {
    assert!(dot_parser::ast::Graphs::try_from(
        r#"digraph{
                edge [overall_factor=1]
                A
                }
                "#
    )
    .is_ok())
}

#[test]
fn test_id_eq() {
    assert!(dot_parser::ast::Graphs::try_from(
        r#"digraph{
                overall_factor=1
                A
                }
                "#
    )
    .is_ok())
}
