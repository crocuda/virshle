{lib, ...}: {
  flake-file.inputs = {
    rust-overlay.url = "github:oxalica/rust-overlay";
  };
  systems = lib.mkDefault lib.systems.flakeExposed;
  perSystem = {
    pkgs,
    system,
    ...
  }: {
    devShells.default = lib.mkDefault (pkgs.mkShell rec {
      # _module.args = import inputs.nixpkgs {
      #   inherit system;
      #   overlays = [inputs.rust-overlay.overlays.default];
      # };
      buildInputs = with pkgs.buildPackages; [
        ## DO NOT
        # grpc-tools # contains protoc
        protobuf

        # protobuf-language-server
        protols
        # formater
        buf

        pkg-config
        openssl
        iproute2

        clang
        llvmPackages.libclang

        # rust vmm uses latest stable and oxalica tend to lag behind.break
        # so we temporary force use of beta.
        (rust-bin.fromRustupToolchainFile ../../rust-toolchain.toml)
        rust-analyzer
      ];
      LIBCLANG_PATH = lib.makeLibraryPath [pkgs.llvmPackages.libclang.lib];

      PROTOBUF_LOCATION = "${pkgs.protobuf}";
      PROTOC = "${PROTOBUF_LOCATION}/bin/protoc";
      PROTOC_INCLUDE = "${PROTOBUF_LOCATION}/include";

      # SeaOrm Sqlite database
      DATABASE_URL = "sqlite:////var/lib/virshle/virshle.sqlite?mode=rwc";
      DBEE_CONNECTIONS = "[
          {
            \"name\": \"virshle_db\",
            \"type\": \"sqlite\",
            \"url\": \"/var/lib/virshle/virshle.sqlite?mode=rwc\"
          }
      ]";
    });
  };
}
