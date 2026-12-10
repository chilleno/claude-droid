// macOS decides whether a program may use Bluetooth by the usage text in its Info.plist. A
// command line program has no bundle, so the plist is embedded in the program file itself —
// without it macOS kills droid-server the moment it touches Bluetooth.
fn main() {
    let plist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Info.plist");
    println!("cargo:rerun-if-changed={}", plist.display());
    println!("cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{}", plist.display());
}
