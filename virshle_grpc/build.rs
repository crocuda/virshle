fn main() {
    let proto_files = ["proto/virshle.proto"];

    tonic_prost_build::configure()
        // Add sorting to structs
        .message_attribute(
            ".",
            r#"#[derive(
                Ord, PartialOrd,
            )]
            "#,
        )
        // Add missing deps for Vec<T> for compat with sorting.
        .message_attribute(
            "AccountList",
            r#"#[derive(
                Eq,
            )]
            "#,
        )
        .message_attribute(
            "GetAccountsArgs",
            r#"#[derive(
                Eq,
            )]
            "#,
        )
        .message_attribute(
            "Account",
            r#"#[derive(
                Eq,
            )]
            "#,
        )
        // Add missing deps for Vec<T> for compat with sorting.
        .message_attribute(
            "VicinityList",
            r#"#[derive(
                Eq,
            )]
            "#,
        )
        .message_attribute(
            "Vicinity",
            r#"#[serde(rename_all(
                serialize = "snake_case",
                deserialize = "snake_case"
            ))]
            "#,
        )
        .type_attribute(
            ".",
            r#"#[derive(
                Serialize, Deserialize,
            )]
            "#,
        )
        .enum_attribute(
            ".",
            r#"#[derive(
                EnumString, EnumIter,
            )]
            "#,
        )
        .enum_attribute(
            ".",
            r#"#[strum(
                ascii_case_insensitive
            )]
            "#,
        )
        .build_server(true)
        .build_client(true)
        .compile_protos(&proto_files, &["proto"])
        .unwrap_or_else(|e| panic!("protobuf compile error: {}", e));
    println!("cargo:rerun-if-changed={:?}", proto_files);
}
