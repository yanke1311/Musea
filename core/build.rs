fn main() {
    cxx_build::bridge("src/lib.rs")
        .std("c++17")
        .compile("musea_core_bridge");
    println!("cargo:rerun-if-changed=src/lib.rs");
}
