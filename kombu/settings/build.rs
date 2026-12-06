fn main() {
    embed_resource::compile("kombu.rc", embed_resource::NONE).manifest_optional().unwrap();
    let root = "../../src";
    let files = [
        format!("{root}/protocol/commands.proto"),
        format!("{root}/ipc/ipc.proto"),
        format!("{root}/protocol/user_dictionary_storage.proto"),
    ];
    let fds = protox::compile(&files, [root]).expect("compile protos");
    prost_build::Config::new()
        .compile_fds(fds)
        .expect("generate rust");
    println!("cargo:rerun-if-changed={root}/protocol");
    println!("cargo:rerun-if-changed={root}/ipc/ipc.proto");

    // Version and build number from kombu/VERSION.
    let text = std::fs::read_to_string("../VERSION").expect("read kombu/VERSION");
    let value = |key: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(key)?.trim_start().strip_prefix('='))
            .map(|v| v.trim().to_string())
            .unwrap_or_else(|| panic!("kombu/VERSION has no {key}"))
    };
    println!("cargo:rustc-env=KOMBU_VERSION={}", value("version"));
    println!("cargo:rustc-env=KOMBU_BUILD={}", value("build"));
    println!("cargo:rerun-if-changed=../VERSION");
}
