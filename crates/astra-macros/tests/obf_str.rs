use astra_macros::obf_str;

#[test]
fn decodes_default_and_custom_keys() {
    let url = obf_str!("https://api.example.com/license");
    assert_eq!(url, "https://api.example.com/license");

    let custom = obf_str!("top-secret-header", "my-key-99");
    assert_eq!(custom, "top-secret-header");

    let escaped = obf_str!("line1\nline2\t\"quoted\"");
    assert_eq!(escaped, "line1\nline2\t\"quoted\"");

    let raw = obf_str!(r#"C:\Program Files\Astra"#);
    assert_eq!(raw, r#"C:\Program Files\Astra"#);

    let empty = obf_str!("");
    assert_eq!(empty, "");
}
