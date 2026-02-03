fn main() {
    cxx_build::bridge("src/cxx_bridge.rs")
        .flag_if_supported("-std=c++14")
        .compile("alpha-input-cxx");

    println!("cargo:rerun-if-changed=src/cxx_bridge.rs");
}
