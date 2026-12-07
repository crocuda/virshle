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
        .type_attribute(
            "CreatVmArgs",
            r#"#[derive(
                Eq,
            )]
            "#,
        )
        .type_attribute(
            "UserData",
            r#"#[derive(
                Eq,
            )]
            "#,
        )
        // Add missing deps for Vec<T> for compat with sorting.
        .type_attribute(
            "VmList",
            r#"#[derive(
                Eq,
            )]
            "#,
        )
        .type_attribute(
            "UserData",
            r#"#[derive(
                Serialize, Deserialize,
            )]
            "#,
        )
        // .enum_attribute(
        //     ".",
        //     r#"#[derive(
        //         EnumString, EnumIter,
        //     )]
        //     "#,
        // )
        // .enum_attribute(
        //     ".",
        //     r#"#[strum(
        //         ascii_case_insensitive
        //     )]
        //     "#,
        // )
        .build_server(true)
        .build_client(true)
        .compile_protos(&proto_files, &["proto"])
        .unwrap_or_else(|e| panic!("protobuf compile error: {}", e));
    println!("cargo:rerun-if-changed={:?}", proto_files);
}
