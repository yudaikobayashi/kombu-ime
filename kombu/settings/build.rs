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
}
