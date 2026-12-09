fn main() {
    println!("cargo::rerun-if-changed=sections.ld");
    println!("cargo::rustc-link-arg=--script=sections.ld");
}
