use std::fs;

#[path = "src/pack_sum.rs"]
mod pack_sum;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/pack_sum.rs");
    for game in ["moba", "bota"] {
        let [image, rules] = [format!("../testdata/{game}/{game}.osdt"), format!("../testdata/{game}/attr_rules.txt")].map(|path| {
            println!("cargo:rerun-if-changed={path}");
            fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
        });
        println!("cargo:rustc-env={}_PACK_SUM={}", game.to_uppercase(), pack_sum::of(&image, &rules));
    }
}
