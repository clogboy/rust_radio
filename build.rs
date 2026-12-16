fn main() {
    slint_build::compile("ui/app.slint")
        .expect("Could not compile Slint UI");
}