fn main() {
    println!("cargo:rerun-if-changed=src/tactic_exception_boundary.cc");
    println!("cargo:rerun-if-changed=src/preferred_moves_boundary.cc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new()
            .cpp(true)
            .std("c++17")
            .flag("-fexceptions")
            .flag("-fcxx-exceptions")
            .file("src/tactic_exception_boundary.cc")
            .file("src/preferred_moves_boundary.cc")
            .compile("fm27_tactic_exception_boundary");
    }
}
